// The runtime: everything a page needs to run Hybrid servers in the tab, and nothing of a
// page's look. The page calls only this module; it never touches the origin private file
// system or WASI itself.
//
//   support()                              → { ok, missing, mobile, folder, device, memory }
//   init({ wasm })                         the module's URL (default: next to this file)
//   servers.list() / create({ name }) / remove(id) / rename(id, name) / get(id)
//   settings.get(id) / set(id, values)     the web shell's settings mode (stopped servers)
//   storage.estimate() / persist() / persisted()
//   zip.exportTo(id, writable, { what }) / exportFile(id, { what }) / importFrom(id, file)
//   folder.attach(id, handle) / detach(id) / sync(id) / status(id) / permit(id) / resolve(id, keep, { backup })
//   tunnel.captcha(id)                     null, or { url, ticket, solved() } before a start
//   start(id, { eulaAccepted, memoryMiB, tunnelTicket, relay, onOutput, onEvent, onExit }) → session
//   session.send(line) / complete(text) / stop() / save() / kill() / running
//   defaults({ memoryMiB })                the memory (512/1024/1536/2048), cores, view distance
//
// Layout in the origin private file system:
//   hybrid/servers/<id>.json        page metadata (name, times, the folder of the files)
//   hybrid/servers/<folder>/        the server's files, the preopen `/` of its runs
//   hybrid/cache/                   Vanilla data, shared by all servers (mounted at /cache)
//   hybrid/tmp/                     temporary files (mounted at /tmp), export temp files
//
// Runs hold Web Locks: `hybrid:server:<id>` (one run, export or import per server across the
// browser's tabs) and `hybrid:running` (one running server per browser, for the memory).

import { loadModule, startServer } from './host.js';
import * as mirror from './mirror.js';
import * as store from './store.js';
import { ZipReader, ZipWriter } from './zip.js';

const ROOT = 'hybrid';
const SERVERS = `${ROOT}/servers`;
const CACHE = `${ROOT}/cache`;
const TMP = `${ROOT}/tmp`;
const MiB = 1 << 20;
const PAGE = 65536;
// Free space below this (or below a tenth of the quota) counts as low.
const LOW_FREE = 500 * MiB;
// How often a running server's folder mirror is synced, and its storage estimated.
// How long a console completion waits for the server's answer (it comes with the next tick).
const COMPLETE_TIMEOUT_MS = 2000;
const MIRROR_EVERY_MS = 5 * 60 * 1000;
const ESTIMATE_EVERY_MS = 60 * 1000;
// The longest a save barrier waits for the server to confirm `save-all flush`.
const SAVE_TIMEOUT_MS = 120 * 1000;
// Files already compressed: stored in a ZIP, not deflated again.
const STORED = /\.(mca|mcc|dat|dat_old|nbt|gz|zip|jar|png|ogg)$/i;

// The endpoints of the production relay. Only a page on the developer's own machine may
// change them (`configure`): a link must never send a user's server to another relay.
const PRODUCTION = {
  gateway: 'wss://{host}:25581/',
  apiRelay: 'https://tunnel.hybrid.local:25581/fetch?url=',
  // The relay's captcha page and its state (served by its gateway).
  captcha: 'https://tunnel.hybrid.local:25581',
};
// The production relay's domain, and the certificate names of its relays (`<id>.relays.<domain>`):
// the only gateways a page may prefer (`start({ relay })`).
const RELAY_DOMAIN = 'tunnel.hybrid.local';
const RELAY_NODE = /^[a-z0-9](?:[a-z0-9-]{0,14}[a-z0-9])?\.relays\.tunnel\.hybrid\.org$/;
const DEVELOPER = ['localhost', '127.0.0.1', '[::1]'].includes(globalThis.location?.hostname);
// The operator's relays whose `/fetch` may answer Mojang's session checks: that answer decides
// who joins under which name, so no other relay may give it.
const OPERATOR_API_RELAYS = ['https://tunnel.hybrid.local:25581'];
let endpoints = { ...PRODUCTION };
let developerEnv = {};
let wasmUrl = new URL('./hybrid-web.wasm', import.meta.url).href;
let compiled = null;
const storageModule = new URL('./storage-opfs.js', import.meta.url).href;
const sessions = new Map();

export class RuntimeError extends Error {
  constructor(code, message, details = {}) {
    super(message);
    this.code = code;
    Object.assign(this, details);
  }
}

// ----- setup -----

// Sets the module's URL (the web bundle names it with its hash).
export function init({ wasm } = {}) {
  if (wasm) {
    wasmUrl = new URL(wasm, location.href).href;
    compiled = null;
  }
}

// Developer pages only (localhost): another relay gateway, API relay and captcha page, extra
// environment.
export function configure({ gateway, apiRelay, captcha, env } = {}) {
  if (!DEVELOPER) throw new RuntimeError('production', 'The relay is fixed on this site.');
  if (gateway !== undefined) endpoints.gateway = gateway || PRODUCTION.gateway;
  if (apiRelay !== undefined) endpoints.apiRelay = apiRelay;
  if (captcha !== undefined) endpoints.captcha = (captcha || PRODUCTION.captcha).replace(/\/$/, '');
  if (env) developerEnv = { ...env };
}

function module() {
  compiled ??= loadModule(wasmUrl).catch((error) => {
    compiled = null;
    throw error;
  });
  return compiled;
}

// ----- support and device -----

function mobile() {
  if (navigator.userAgentData && typeof navigator.userAgentData.mobile === 'boolean') return navigator.userAgentData.mobile;
  const coarse = globalThis.matchMedia?.('(pointer: coarse)').matches;
  return Boolean(coarse && Math.min(screen.width, screen.height) < 768);
}

// A tiny module with a shared memory and an atomic: whether the browser runs wasm threads.
const THREADS = new Uint8Array([
  0, 97, 115, 109, 1, 0, 0, 0, 1, 4, 1, 96, 0, 0, 3, 2, 1, 0, 5, 4, 1, 3, 1, 1, 10, 11, 1, 9, 0,
  65, 0, 254, 16, 2, 0, 26, 11,
]);

// What this browser and device can do: `ok` when a server can run here; `missing` names the
// features that lack; `folder` whether an own folder can be attached.
export async function support() {
  const missing = [];
  if (!globalThis.crossOriginIsolated) missing.push('cross-origin isolation');
  if (typeof SharedArrayBuffer === 'undefined') missing.push('SharedArrayBuffer');
  try {
    if (!WebAssembly.validate(THREADS)) missing.push('WebAssembly threads');
  } catch {
    missing.push('WebAssembly threads');
  }
  if (!navigator.storage?.getDirectory) missing.push('origin private file system');
  else {
    try {
      await store.probe();
    } catch {
      missing.push('file access in workers');
    }
  }
  if (typeof CompressionStream === 'undefined' || typeof DecompressionStream === 'undefined') missing.push('CompressionStream');
  if (!navigator.locks) missing.push('Web Locks');
  const device = {
    cores: navigator.hardwareConcurrency || 1,
    memoryGiB: navigator.deviceMemory ?? null,
    mobile: mobile(),
  };
  const memory = device.memoryGiB !== null && device.memoryGiB < 4 ? 'too-little' : 'ok';
  return {
    ok: missing.length === 0 && !device.mobile && memory === 'ok',
    missing,
    mobile: device.mobile,
    memory,
    folder: typeof globalThis.showDirectoryPicker === 'function',
    device,
  };
}

// The memory choices of a server (MiB): never more than 2 GiB, the host plays on the same machine.
export const MEMORY_CHOICES = [512, 1024, 1536, 2048];
const DEFAULT_MEMORY = 1024;

// Every thread's stack (`hybrid_platform::thread::STACK`, `RUST_MIN_STACK`) is reserved in
// the memory, of which a thread touches only the little it uses: untouched pages take no RAM.
const STACK_MiB = 16;
// The module's own memory (its data and the main thread's 8 MiB stack: 17.4 MiB) and the C
// library allocator's own tables, outside the live heap the server's budget counts.
const FIXED_MiB = 32;
// The memory's largest size in pages (wasm32: 4 GiB).
const MAX_PAGES = 65536;

// Room for the threads the server runs at once with `cores` cores (worker pools, storage,
// network, the scoped threads of the start): measured 23 at 4 cores and 33 at 8, twice that.
const maxThreads = (cores) => 5 * cores + 24;

// The memory, cores and budget a start uses: `memoryMiB` one of MEMORY_CHOICES (default
// 1024; others are refused with `memory`). Half the cores (1–8), at most one per 128 MiB.
// The memory's maximum (`pages`) is `memoryMiB` and room for the threads' stacks on top, as
// their reservations take address space but hardly RAM; the server's memory budget is
// `memoryMiB` less the module's fixed memory, and its live heap stays within it
// (`performance.overload.memory-percent`). `viewDistance` is the form's default for a new world.
export function defaults({ memoryMiB = DEFAULT_MEMORY } = {}) {
  if (!MEMORY_CHOICES.includes(memoryMiB)) {
    throw new RuntimeError('memory', `The memory is one of ${MEMORY_CHOICES.join(', ')} MiB.`);
  }
  const bytes = memoryMiB * MiB;
  const cores = Math.max(1, Math.min(8, Math.floor((navigator.hardwareConcurrency || 2) / 2), Math.floor(bytes / (128 * MiB))));
  const pages = Math.min(MAX_PAGES, ((memoryMiB + maxThreads(cores) * STACK_MiB) * MiB) / PAGE);
  const budgetMiB = memoryMiB - FIXED_MiB;
  const viewDistance = budgetMiB < 1024 ? 6 : budgetMiB < 2048 ? 8 : 10;
  return { memoryMiB, pages, cores, budgetMiB, viewDistance };
}

// ----- storage -----

export const storage = {
  // { usage, quota, free, low, persisted }.
  async estimate() {
    const { usage = 0, quota = 0 } = await navigator.storage.estimate();
    const free = Math.max(0, quota - usage);
    const persisted = (await navigator.storage.persisted?.()) ?? false;
    return { usage, quota, free, low: free < LOW_FREE || free < quota / 10, persisted };
  },
  // Asks the browser to keep the files (call it from a click: some browsers ask the user).
  persist: async () => (await navigator.storage.persist?.()) ?? false,
  persisted: async () => (await navigator.storage.persisted?.()) ?? false,
};

async function needSpace(bytes, what) {
  const { free } = await storage.estimate();
  if (bytes > free) {
    throw new RuntimeError('storage-full', `${what} needs ${Math.ceil(bytes / MiB)} MiB, the browser has ${Math.floor(free / MiB)} MiB free.`, { need: bytes, free });
  }
}

// ----- locks -----

// Takes the lock `name` if no tab holds it; returns its release, or null.
function hold(name) {
  return new Promise((resolve, reject) => {
    navigator.locks
      .request(name, { ifAvailable: true }, (lock) => {
        if (!lock) {
          resolve(null);
          return undefined;
        }
        return new Promise((release) => resolve(release));
      })
      .catch(reject);
  });
}

const serverLock = (id) => `hybrid:server:${id}`;

// Runs `work` while this tab holds the server's lock (the server is not running anywhere).
async function exclusive(id, work) {
  if (sessions.has(id)) throw new RuntimeError('running', 'Stop the server first.');
  const release = await hold(serverLock(id));
  if (!release) throw new RuntimeError('busy', 'This server is running or busy in another tab.');
  try {
    return await work();
  } finally {
    release();
  }
}

async function heldLocks() {
  const { held = [] } = await navigator.locks.query();
  return new Set(held.map((lock) => lock.name));
}

// ----- servers -----

const metaPath = (id) => `${SERVERS}/${id}.json`;
const folderPath = (meta) => `${SERVERS}/${meta.folder}`;

async function readMeta(id) {
  const dir = await store.folderAt(await store.opfsRoot(), SERVERS);
  if (!dir) return null;
  try {
    return JSON.parse(await (await (await dir.getFileHandle(`${id}.json`)).getFile()).text());
  } catch (error) {
    if (error.name === 'NotFoundError') return null;
    throw error;
  }
}

async function meta(id) {
  const found = await readMeta(id);
  if (!found) throw new RuntimeError('missing', `There is no server ${id}.`);
  return found;
}

const writeMeta = (value) => store.writeText(metaPath(value.id), JSON.stringify(value));

async function updateMeta(id, change) {
  const value = await meta(id);
  change(value);
  await writeMeta(value);
  return value;
}

function newId() {
  const bytes = crypto.getRandomValues(new Uint8Array(6));
  return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
}

const view = (value, locks) => ({
  id: value.id,
  name: value.name,
  created: value.created,
  lastStart: value.lastStart ?? null,
  lastExport: value.lastExport ?? null,
  folder: value.mirror ? { name: value.mirror.name } : null,
  running: locks.has(serverLock(value.id)),
  here: sessions.has(value.id),
});

export const servers = {
  // [{ id, name, created, lastStart, lastExport, folder: { name } | null, running, here }],
  // oldest first; `running` = a tab runs or exports it, `here` = this tab runs it.
  async list() {
    const dir = await store.folderAt(await store.opfsRoot(), SERVERS);
    if (!dir) return [];
    const locks = await heldLocks();
    const list = [];
    for await (const [name, handle] of dir.entries()) {
      if (handle.kind !== 'file' || !name.endsWith('.json')) continue;
      try {
        list.push(view(JSON.parse(await (await handle.getFile()).text()), locks));
      } catch {
        // A metadata file written half: left out.
      }
    }
    return list.sort((a, b) => a.created - b.created);
  },
  async get(id) {
    return view(await meta(id), await heldLocks());
  },
  // A new empty server; its files appear at its first start (or `settings.set`).
  async create({ name = 'My server' } = {}) {
    const id = newId();
    const value = { id, name: String(name).slice(0, 64), created: Date.now(), folder: id };
    await store.mkdirs(folderPath(value));
    await writeMeta(value);
    return view(value, new Set());
  },
  async remove(id) {
    const value = await meta(id);
    await exclusive(id, async () => {
      await store.remove(folderPath(value));
      await store.remove(`${TMP}/${id}`);
      await store.remove(metaPath(id));
      await store.forgetFolder(id).catch(() => {});
    });
  },
  async rename(id, name) {
    return view(await updateMeta(id, (v) => {
      v.name = String(name).slice(0, 64);
    }), await heldLocks());
  },
};

// ----- runs -----

// The storage, mounts and environment of a run of the server `value`.
// The gateway of the relay the page chose for the tunnel, tried before the domain's (see
// kernel.js); only one of the production relay's own names, and not when a developer page
// changed the gateway.
function preferredGateway(relay) {
  if (typeof relay !== 'string' || !RELAY_NODE.test(relay) || endpoints.gateway !== PRODUCTION.gateway) return null;
  return { host: RELAY_DOMAIN, url: `wss://${relay}:25581/` };
}

function runOptions(value, { memoryMiB, env = {}, relay }) {
  const { pages, cores, budgetMiB } = defaults({ memoryMiB });
  return {
    maximum: pages,
    storage: { module: storageModule, root: folderPath(value) },
    mounts: [
      { at: 'cache', storage: { module: storageModule, root: CACHE } },
      { at: 'tmp', storage: { module: storageModule, root: `${TMP}/${value.id}` } },
    ],
    env: {
      HYBRID_DIR: '/',
      HYBRID_LISTEN_FD: '4',
      TMPDIR: '/tmp',
      HYBRID_CORES: String(cores),
      HYBRID_PERFORMANCE__BUDGET__MEMORY: String(budgetMiB),
      // The chosen memory in bytes, for the shell's memory statistics.
      HYBRID_WEB_MEMORY_LIMIT: String(memoryMiB * MiB),
      ...(DEVELOPER ? developerEnv : {}),
      ...env,
    },
    gateway: endpoints.gateway,
    preferredGateway: preferredGateway(relay),
    apiRelay: operatorApiRelay(endpoints.apiRelay),
    spawn: (kind) => new Worker(new URL(`./${kind}.js`, import.meta.url), { type: 'module' }),
    channel: () => {
      const c = new MessageChannel();
      return [c.port1, c.port2];
    },
  };
}

// Runs the web shell once with `args` (no server) and returns its standard output.
async function runShell(value, args) {
  const { module: compiledModule, limits } = await module();
  let out = '';
  let err = '';
  const { memoryMiB } = defaults();
  return new Promise((resolve, reject) => {
    startServer({
      module: compiledModule,
      limits,
      args,
      ...runOptions(value, { memoryMiB }),
      onOutput: (text, stream) => {
        if (stream === 'stderr') err += text;
        else out += text;
      },
      onExit: (code, error) => {
        if (code === 0) resolve(out);
        else reject(new RuntimeError('settings', (error || err.trim() || `exit code ${code}`).split('\n').pop()));
      },
    }).catch(reject);
  });
}

// The last line of `out` that is a JSON object.
function lastJson(out) {
  const line = out.split('\n').reverse().find((l) => l.trim().startsWith('{'));
  if (!line) throw new RuntimeError('settings', 'The server printed no settings.');
  return JSON.parse(line);
}

export const settings = {
  // The form's values: level-name, level-seed, gamemode, difficulty, view-distance,
  // simulation-distance, max-players, white-list, enforce-whitelist, motd, profile; also
  // whitelist (names) and world-exists.
  async get(id) {
    const value = await meta(id);
    return exclusive(id, async () => lastJson(await runShell(value, ['settings', 'get'])));
  },
  // Writes the given keys through the server's own config files (stopped servers only).
  async set(id, values) {
    const value = await meta(id);
    await exclusive(id, () => runShell(value, ['settings', 'set', JSON.stringify(values)]));
  },
};

// Starts the server `id` in this tab. `eulaAccepted: true` (the user's click on Start next to
// the Minecraft EULA sentence) writes `eula.txt` with `eula=true` into the server's folder
// like Vanilla when it does not hold that yet; without it a server whose `eula.txt` does not
// accept the EULA is refused (`eula`), as Vanilla refuses to start. Calls `onOutput(text, stream)`, `onEvent(event)` (the web shell's status events and
// the runtime's own: { event: 'storage', ...estimate }, { event: 'folder', state, ... }) and
// `onExit(code, error)`. `relay`: the certificate name of the relay the page measured best
// (`<id>.relays.tunnel.hybrid.local`); the tunnel goes through its gateway while that answers.
// Throws a RuntimeError: `busy` (another tab), `another-running` (another server runs in this
// browser), `folder-conflict` (see folder.resolve).
export async function start(id, { eulaAccepted = false, memoryMiB, tunnelTicket, relay, onOutput = () => {}, onEvent = () => {}, onExit = () => {} } = {}) {
  if (sessions.has(id)) throw new RuntimeError('running', 'The server is already running.');
  const value = await meta(id);
  const running = await hold('hybrid:running');
  if (!running) throw new RuntimeError('another-running', 'Another server is running in this browser: stop it first.');
  const own = await hold(serverLock(id));
  if (!own) {
    running();
    throw new RuntimeError('busy', 'This server is running in another tab.');
  }
  const releaseAll = () => {
    own();
    running();
  };
  let current;
  try {
    current = await folderBeforeStart(value, onEvent);
    await acceptEula(current, eulaAccepted);
    await store.remove(`${TMP}/${id}`);
    defaults({ memoryMiB });
    const { module: compiledModule, limits } = await module();
    onEvent({ event: 'storage', ...(await storage.estimate()) });
    const session = await launch(current, { memoryMiB, tunnelTicket, relay, compiledModule, limits, onOutput, onEvent, onExit, releaseAll });
    return session;
  } catch (error) {
    releaseAll();
    throw error;
  }
}

// ----- the relay's captcha -----

export const tunnel = {
  // Before a start: whether the relay asks for a captcha before the server's new tunnel. Null
  // when none is needed (captcha off, the relay unreachable, or a pass the relay gave the server
  // earlier is still valid); else { url, ticket, solved() }: the page opens `url` in a window
  // (this page is cross-origin isolated and cannot embed it), `solved()` resolves true once the
  // check is solved (false after 15 minutes), and the start gets `tunnelTicket: ticket`.
  async captcha(id) {
    const value = await meta(id);
    try {
      const text = await new Response(await opfsSource(value).stream('tunnel.pass')).text();
      const [, pass, expires] = text.split('\n');
      if (pass && Number(expires) > Date.now() / 1000 + 60) return null;
    } catch {
      // No pass yet.
    }
    // 32 hex digits (16 random bytes): the relay and the server take no other ticket.
    const ticket = Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, '0')).join('');
    // A relay that does not answer must not hold the start: the first ask gives up after 5 s.
    const state = async (ms = 10000) =>
      (await fetch(`${endpoints.captcha}/captcha/state?t=${ticket}`, { cache: 'no-store', signal: AbortSignal.timeout(ms) })).json();
    let first;
    try {
      first = await state(5000);
    } catch {
      return null;
    }
    if (!first.enabled) return null;
    return {
      url: `${first.page}/captcha?t=${ticket}`,
      ticket,
      async solved() {
        const until = Date.now() + 15 * 60 * 1000;
        while (Date.now() < until) {
          await new Promise((resolve) => setTimeout(resolve, 2000));
          try {
            if ((await state()).solved) return true;
          } catch {
            // Try again.
          }
        }
        return false;
      },
    };
  },
};

// Writes `eula.txt` accepting the EULA (Vanilla's format) when `accepted` and the server's
// file does not accept it yet; refuses a server that has not accepted it otherwise.
async function acceptEula(value, accepted) {
  let text = '';
  try {
    text = await new Response(await opfsSource(value).stream('eula.txt')).text();
  } catch {
    // No eula.txt yet.
  }
  if (/^\s*eula\s*=\s*true\s*$/m.test(text)) return;
  if (!accepted) {
    throw new RuntimeError('eula', 'You need to agree to the Minecraft EULA (https://aka.ms/MinecraftEULA) to run the server.');
  }
  const date = new Date().toString().replace(/^(\w+) (\w+) (\d+) (\d+) ([\d:]+) .*$/, '$1 $2 $3 $5 $4');
  await store.writeText(`${folderPath(value)}/eula.txt`, '#By changing the setting below to TRUE you are indicating your agreement to our EULA (https://aka.ms/MinecraftEULA).\n'
    + `#${date}\neula=true\n`);
}

async function launch(value, { memoryMiB, tunnelTicket, relay, compiledModule, limits, onOutput, onEvent, onExit, releaseAll }) {
  const id = value.id;
  const listeners = new Set();
  const timers = [];
  let barrier = Promise.resolve();
  let server;
  // Open completion requests by id: their resolve functions.
  const completions = new Map();
  let completionId = 0;
  const session = {
    id,
    running: true,
    // Control characters would end or forge the line (`complete` requests start with one).
    send: (line) => server.send(String(line).replace(/[\u0000-\u001f\u007f]/g, ' ')),
    // The Tab completion of the console line `text` (players' suggestions, an optional `/`
    // first): { start, matches }, `start` the index in `text` where the matches replace the
    // rest; null when the server does not answer in time.
    complete: (text) => {
      const id = ++completionId;
      server.send(`\u0001complete ${id} ${String(text).replace(/[\u0000-\u001f\u007f]/g, ' ')}`);
      return new Promise((resolve) => {
        const timer = setTimeout(() => {
          completions.delete(id);
          resolve(null);
        }, COMPLETE_TIMEOUT_MS);
        completions.set(id, (answer) => {
          clearTimeout(timer);
          completions.delete(id);
          resolve(answer);
        });
      });
    },
    stop: () => server.stop(),
    kill: () => server.kill(),
    // The save barrier (Vanilla's backup protocol): `save-off`, `save-all flush`, `work()`
    // while nothing writes, `save-on`. Without `work` it only saves.
    save: (work = async () => {}) => {
      const run = barrier.then(() => saveBarrier(server, listeners, work));
      barrier = run.catch(() => {});
      return run;
    },
  };
  const notify = (kind, payload) => {
    for (const listener of listeners) listener(kind, payload);
  };
  const syncMirror = () => {
    if (value.mirror && session.running) {
      session.save(() => mirrorPush(id, store.kernelSource(server), onEvent)).catch((error) => onEvent({ event: 'folder', state: 'error', message: String(error.message) }));
    }
  };
  const hidden = () => document.visibilityState === 'hidden' && syncMirror();
  server = await startServer({
    module: compiledModule,
    limits,
    ...runOptions(value, { memoryMiB, env: tunnelTicket ? { HYBRID_TUNNEL_TICKET: tunnelTicket } : {}, relay }),
    onOutput: (text, stream) => {
      notify('output', text);
      onOutput(text, stream);
    },
    onEvent: (event) => {
      if (event.event === 'completion') {
        completions.get(event.id)?.({ start: event.start, matches: event.matches ?? [] });
        return;
      }
      notify('event', event);
      onEvent(event);
    },
    onExit: async (code, error) => {
      session.running = false;
      sessions.delete(id);
      for (const timer of timers) clearInterval(timer);
      document.removeEventListener('visibilitychange', hidden);
      try {
        if (value.mirror) await mirrorPush(id, opfsSource(value), onEvent, true);
      } catch (e) {
        onEvent({ event: 'folder', state: 'error', message: String(e.message) });
      } finally {
        releaseAll();
        onExit(code, error);
      }
    },
  });
  sessions.set(id, session);
  internals.set(session, server);
  await updateMeta(id, (v) => {
    v.lastStart = Date.now();
    if (v.mirror) v.mirror.dirty = true;
  }).catch(() => {});
  timers.push(setInterval(() => storage.estimate().then((e) => onEvent({ event: 'storage', ...e }), () => {}), ESTIMATE_EVERY_MS));
  if (value.mirror) {
    timers.push(setInterval(syncMirror, MIRROR_EVERY_MS));
    document.addEventListener('visibilitychange', hidden);
  }
  return session;
}

// Whether the console output holds the answer to `save-all`: a log line (`[time] [thread/LEVEL]: `,
// the console's feedback behind `System chat: `) that is exactly it, so no chat line of a
// player can fake it.
export function confirmsSave(output) {
  return /^\[[^\]\n]*\] \[[^\]\n]*\]: (?:System chat: )?Saved the game\r?$/m.test(output);
}

async function saveBarrier(server, listeners, work) {
  let done;
  const saved = new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      listeners.delete(listener);
      reject(new RuntimeError('save-timeout', 'The server did not confirm the save.'));
    }, SAVE_TIMEOUT_MS);
    let output = '';
    const listener = (kind, payload) => {
      // The answer to `save-all flush` (a `saved` event may come from an autosave meanwhile).
      if (kind === 'output' && confirmsSave((output = (output + payload).slice(-4096)))) {
        clearTimeout(timer);
        listeners.delete(listener);
        resolve();
      }
    };
    listeners.add(listener);
    done = () => {
      clearTimeout(timer);
      listeners.delete(listener);
    };
  });
  server.send('save-off');
  server.send('save-all flush');
  try {
    await saved;
    return await work();
  } finally {
    done();
    server.send('save-on');
  }
}

// ----- files of a server (for export and the mirror) -----

const opfsSource = (value) => lazySource(folderPath(value));

// A source over the OPFS folder `path`, opened at first use.
function lazySource(path) {
  let source = null;
  const get = async () => {
    source ??= store.handleSource(await store.folderAt(await store.opfsRoot(), path, true));
    return source;
  };
  return {
    list: async (p) => (await get()).list(p),
    stat: async (p) => (await get()).stat(p),
    stream: async (p) => (await get()).stream(p),
  };
}

// Runs `work(source, value)` on the server's files in a consistent state: behind a save
// barrier when this tab runs it, else under its lock.
async function withFiles(id, work) {
  const session = sessions.get(id);
  if (session) return session.save(async () => work(store.kernelSource(internals.get(session)), await meta(id)));
  const value = await meta(id);
  return exclusive(id, () => work(opfsSource(value), value));
}

// The running server behind a session (kept out of the session's public face).
const internals = new WeakMap();

// The world's folder name (`level-name` of server.properties, default `world`).
async function levelName(source) {
  try {
    const text = await new Response(await source.stream('server.properties')).text();
    const line = text.split(/\r?\n/).find((l) => /^\s*level-name\s*[=:]/.test(l));
    const name = line ? line.replace(/^\s*level-name\s*[=:]\s*/, '').trim() : '';
    return name.replaceAll('\\', '') || 'world';
  } catch {
    return 'world';
  }
}

// ----- ZIP export and import -----

async function writeZip(source, sink, what) {
  const world = what === 'world' ? await levelName(source) : '';
  const files = await store.walk(source, world);
  const zip = new ZipWriter(sink);
  for (const file of files) {
    const full = world ? `${world}/${file.path}` : file.path;
    await zip.add(full, { size: file.size, mtimeMs: file.mtimeMs, stream: await source.stream(full), store: STORED.test(file.path) });
  }
  await zip.close();
  return files.reduce((n, f) => n + f.size, 0);
}

// Where the files of an archive go: a whole server (its `server.properties` next to the world
// folder) or a world (Vanilla's singleplayer save, or the bare world folder). The world is
// found by its `level.dat` at most two folders deep. [{ from, to }] relative paths.
export function importPlan(paths) {
  const worlds = paths.filter((p) => p.split('/').pop() === 'level.dat' && p.split('/').length <= 3);
  if (worlds.length === 0) {
    throw new RuntimeError('no-world', 'This archive holds no Minecraft world (no level.dat): export a world or a whole server.');
  }
  worlds.sort((a, b) => a.split('/').length - b.split('/').length);
  const worldDir = worlds[0].split('/').slice(0, -1).join('/');
  const parent = worldDir.split('/').slice(0, -1).join('/');
  const prefix = (dir) => (dir ? `${dir}/` : '');
  const hasProperties = worldDir !== '' && paths.includes(`${prefix(parent)}server.properties`);
  const root = hasProperties ? parent : worldDir;
  const files = paths
    .filter((p) => p.startsWith(prefix(root)))
    .map((p) => ({ from: p, rel: p.slice(prefix(root).length) }))
    .filter(({ rel }) => !(hasProperties && /^(cache|tmp)(\/|$)/.test(rel)));
  return { kind: hasProperties ? 'server' : 'world', files };
}

// Writes `items` ([{ path, stream() }]) into a new server folder, keeping the files of the
// current folder `keep(path)` accepts (copied), and switches the server to it when all is
// written; the old folder is removed then. On failure the new folder is removed.
async function replaceFiles(value, items, keep) {
  const folder = `${value.id}~${Date.now().toString(36)}`;
  const target = `${SERVERS}/${folder}`;
  try {
    await store.mkdirs(target);
    const current = opfsSource(value);
    for (const file of await store.walk(current)) {
      if (keep(file.path)) await (await current.stream(file.path)).pipeTo(store.writeStream(`${target}/${file.path}`));
    }
    for (const item of items) await (await item.stream()).pipeTo(store.writeStream(`${target}/${item.path}`));
  } catch (error) {
    await store.remove(target).catch(() => {});
    throw error;
  }
  const old = folderPath(value);
  value.folder = folder;
  await writeMeta(value);
  await store.remove(old).catch(() => {});
  return value;
}

export const zip = {
  // Writes the server (`what: 'server'`: config, whitelist, ops, world; never the Vanilla data)
  // or its world only (`'world'`: the world folder, for `.minecraft/saves`) as a ZIP into
  // `writable` (a WritableStream, e.g. from showSaveFilePicker). Works while it runs (behind a
  // save barrier). Returns the bytes of the files.
  async exportTo(id, writable, { what = 'server' } = {}) {
    const bytes = await withFiles(id, (source) => writeZip(source, writable, what));
    await updateMeta(id, (v) => {
      v.lastExport = Date.now();
    }).catch(() => {});
    return bytes;
  },
  // The same as a File in the origin's storage (browsers without showSaveFilePicker): the page
  // downloads it (URL.createObjectURL). It needs the archive's size free, checked first.
  async exportFile(id, { what = 'server' } = {}) {
    const path = `${TMP}/export-${id}.zip`;
    await store.remove(path);
    await withFiles(id, async (source) => {
      const world = what === 'world' ? await levelName(source) : '';
      const size = (await store.walk(source, world)).reduce((n, f) => n + f.size, 0);
      await needSpace(size + 16 * MiB, 'The export');
      await writeZip(source, store.writeStream(path), what);
    });
    const value = await updateMeta(id, (v) => {
      v.lastExport = Date.now();
    });
    const dir = await store.folderAt(await store.opfsRoot(), TMP);
    const file = await (await dir.getFileHandle(`export-${id}.zip`)).getFile();
    const name = `${value.name.replace(/[^\w.-]+/g, '-') || 'server'}-${what}.zip`;
    return new File([file], name, { type: 'application/zip' });
  },
  // Imports a ZIP (a whole server, a singleplayer save or a bare world) into the stopped server
  // `id`: a world replaces the server's world, a server replaces its files. Checks paths
  // (no `..`, absolute paths, links), sizes (against free space; entries that inflate beyond
  // their size abort) and writes into a new folder that replaces the old only when complete.
  // Returns { kind: 'world'|'server', files, bytes }.
  async importFrom(id, file) {
    await meta(id);
    const reader = new ZipReader(file);
    const entries = (await reader.entries()).filter((e) => e.path !== null);
    const byPath = new Map(entries.map((e) => [e.path, e]));
    const plan = importPlan(entries.map((e) => e.path));
    const bytes = plan.files.reduce((n, f) => n + byPath.get(f.from).size, 0);
    await needSpace(bytes + 16 * MiB, 'The import');
    return exclusive(id, async () => {
      const current = await meta(id);
      const world = plan.kind === 'world' ? await levelName(opfsSource(current)) : '';
      const items = plan.files.map(({ from, rel }) => ({
        path: world ? `${world}/${rel}` : rel,
        stream: () => reader.stream(byPath.get(from)),
      }));
      const keep = plan.kind === 'world' ? (p) => p !== world && !p.startsWith(`${world}/`) : () => false;
      await replaceFiles(current, items, keep);
      if (current.mirror) await updateMeta(id, (v) => (v.mirror.dirty = true));
      return { kind: plan.kind, files: items.length, bytes };
    });
  },
};

// ----- own folder (Chromium) -----

async function mirrorHandle(id) {
  const handle = await store.savedFolder(id);
  if (!handle) throw new RuntimeError('no-folder', 'No folder is attached.');
  return handle;
}

async function permission(handle) {
  return handle.queryPermission ? handle.queryPermission({ mode: 'readwrite' }) : 'granted';
}

// Copies the server's files into its folder (`final`: after the server stopped, which ends a
// run's changes). Sends `folder` events: synced, error.
async function mirrorPush(id, source, onEvent, final = false) {
  const value = await meta(id);
  if (!value.mirror) return null;
  const handle = await store.savedFolder(id);
  if (!handle || (await permission(handle)) !== 'granted') {
    onEvent({ event: 'folder', state: 'out-of-date', message: 'No permission for the folder: it is not up to date.' });
    return null;
  }
  const result = await mirror.push(source, value.mirror.base, handle);
  if (final) await updateMeta(id, (v) => v.mirror && (v.mirror.dirty = false));
  onEvent({ event: 'folder', state: 'synced', ...result });
  return result;
}

// Before a start: brings the server in step with its folder. A folder changed elsewhere while
// the server did not change is copied in; both changed is a conflict (`folder-conflict`).
async function folderBeforeStart(value, onEvent) {
  if (!value.mirror) return value;
  const handle = await store.savedFolder(value.id);
  if (!handle || (await permission(handle)) !== 'granted') {
    onEvent({ event: 'folder', state: 'out-of-date', message: 'No permission for the folder: the server starts from the browser storage.' });
    return value;
  }
  const manifest = await mirror.readManifest(handle);
  if (!(await mirror.folderChanged(handle, manifest))) return value;
  if (value.mirror.dirty) {
    throw new RuntimeError('folder-conflict', 'The folder and the browser storage both changed since the last sync.', { id: value.id });
  }
  const pulled = await pullFolder(value, handle);
  onEvent({ event: 'folder', state: 'pulled' });
  return pulled;
}

// Copies the folder into the server (under the mirror's base), replacing what was there.
async function pullFolder(value, handle) {
  const base = value.mirror.base;
  const items = (await mirror.folderFiles(handle)).map((f) => ({ path: base ? `${base}/${f.path}` : f.path, stream: f.stream }));
  await needSpace(items.reduce((n, f) => n + f.size, 0) + 16 * MiB, 'Copying the folder');
  const keep = base ? (p) => p !== base && !p.startsWith(`${base}/`) : () => false;
  const next = await replaceFiles(value, items, keep);
  await mirror.adopt(opfsSource(next), base, handle);
  next.mirror.dirty = false;
  await writeMeta(next);
  return next;
}

export const folder = {
  // Attaches the folder `handle` (from showDirectoryPicker({ mode: 'readwrite' }), in a click)
  // to the stopped server: an empty folder gets the server's files; a folder with a world (or
  // a whole server, or an earlier mirror) is copied into the server. Returns
  // { name, copied: 'out'|'in' }.
  async attach(id, handle) {
    if (!handle || handle.kind !== 'directory') throw new RuntimeError('no-folder', 'Pick a folder.');
    if ((await permission(handle)) !== 'granted') throw new RuntimeError('permission', 'The folder needs read and write permission.');
    return exclusive(id, async () => {
      let value = await meta(id);
      const manifest = await mirror.readManifest(handle);
      let base = '';
      let copied = 'out';
      if (manifest) {
        base = manifest.base ?? '';
        copied = 'in';
      } else if (!(await mirror.isEmpty(handle))) {
        const files = await mirror.folderFiles(handle);
        const plan = importPlan(files.map((f) => f.path));
        if (plan.files.length !== files.length) {
          throw new RuntimeError('folder-layout', 'Pick an empty folder, a world folder or a server folder.');
        }
        base = plan.kind === 'world' ? await levelName(opfsSource(value)) : '';
        copied = 'in';
      }
      await store.saveFolder(id, handle);
      value.mirror = { name: handle.name, base, dirty: false };
      await writeMeta(value);
      if (copied === 'in') value = await pullFolder(value, handle);
      else await mirror.push(opfsSource(value), base, handle);
      return { name: handle.name, copied };
    });
  },
  // Forgets the folder (its files stay).
  async detach(id) {
    await updateMeta(id, (v) => {
      delete v.mirror;
    });
    await store.forgetFolder(id);
  },
  // { attached, name, permission: 'granted'|'prompt'|'denied' }.
  async status(id) {
    const value = await meta(id);
    const handle = value.mirror ? await store.savedFolder(id) : null;
    return { attached: Boolean(handle), name: value.mirror?.name ?? null, permission: handle ? await permission(handle) : null };
  },
  // Asks for the folder's permission again (call it from a click, e.g. Start).
  async permit(id) {
    const handle = await mirrorHandle(id);
    if ((await permission(handle)) === 'granted') return 'granted';
    return handle.requestPermission({ mode: 'readwrite' });
  },
  // Copies the server's changed files into the folder now (behind a save barrier while it runs).
  async sync(id) {
    return withFiles(id, (source) => mirrorPush(id, source, () => {}, !sessions.has(id)));
  },
  // Ends a `folder-conflict`: `keep: 'browser'` keeps the browser's files and first copies the
  // folder's into `world-conflict-<time>/` inside it; `keep: 'folder'` takes the folder's files
  // and first writes the browser's as a ZIP into `backup` (a WritableStream, required).
  async resolve(id, keep, { backup } = {}) {
    const handle = await mirrorHandle(id);
    return exclusive(id, async () => {
      const value = await meta(id);
      if (keep === 'browser') {
        const kept = await mirror.keepConflict(handle);
        await mirror.push(opfsSource(value), value.mirror.base, handle);
        await updateMeta(id, (v) => (v.mirror.dirty = false));
        return { kept };
      }
      if (keep !== 'folder') throw new RuntimeError('choice', "keep is 'browser' or 'folder'");
      if (!backup) throw new RuntimeError('backup', 'Keeping the folder needs a backup of the browser files.');
      await writeZip(opfsSource(value), backup, 'server');
      await pullFolder(value, handle);
      return { kept: 'backup' };
    });
  },
};

// Whether this page may `configure` (it runs on the developer's machine).
export const developer = DEVELOPER;

// The API relay prefix the server may use: one of the operator's relays (`/fetch?url=`), any
// on a developer page; else none (Mojang's APIs then fail, and no one can join).
export function operatorApiRelay(prefix, developerPage = DEVELOPER) {
  if (!prefix || developerPage) return prefix || '';
  try {
    const url = new URL(prefix);
    const ok = OPERATOR_API_RELAYS.includes(url.origin) && url.pathname === '/fetch' && url.search === '?url=' && !url.hash;
    return ok ? prefix : '';
  } catch {
    return '';
  }
}
