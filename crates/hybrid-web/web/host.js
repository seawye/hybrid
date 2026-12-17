// Starts the server: the shared memory, the kernel worker and one worker per thread of the
// module. Used by the runtime (`runtime.js`) and by the tests under Node, which bring their own
// way to start workers.

import { onMessage } from './wasi.js';

// Thrown by `memoryImport` when `bytes` end before its import section does.
const INCOMPLETE = new Error('the module ends before its import section');

// The limits of the memory the module imports (`env.memory`), read from its import section
// (`bytes` may be only the module's start).
export function memoryImport(bytes) {
  let at = 8;
  const leb = () => {
    let result = 0;
    let shift = 0;
    for (;;) {
      if (at >= bytes.length) throw INCOMPLETE;
      const byte = bytes[at++];
      result += (byte & 0x7f) * 2 ** shift;
      if (!(byte & 0x80)) return result;
      shift += 7;
    }
  };
  const name = () => {
    const len = leb();
    const value = new TextDecoder().decode(bytes.subarray(at, at + len));
    at += len;
    return value;
  };
  const limits = () => {
    const flags = bytes[at++];
    const initial = leb();
    const maximum = flags & 1 ? leb() : undefined;
    return { initial, maximum, shared: (flags & 2) !== 0 };
  };
  for (;;) {
    if (at >= bytes.length) throw INCOMPLETE;
    const id = bytes[at++];
    const size = leb();
    const end = at + size;
    if (id !== 2) {
      at = end;
      continue;
    }
    if (end > bytes.length) throw INCOMPLETE;
    for (let count = leb(); count > 0; count--) {
      const module = name();
      const field = name();
      const kind = bytes[at++];
      if (kind === 0) leb();
      else if (kind === 1) {
        at++;
        limits();
      } else if (kind === 2) {
        const memory = limits();
        if (module === 'env' && field === 'memory') return memory;
      } else if (kind === 3) at += 2;
      else if (kind === 4) {
        at++;
        leb();
      }
    }
    break;
  }
  throw new Error('the module imports no memory');
}

// Compiles the module at `url` while it downloads (`compileStreaming`) and reads its memory
// limits from the first bytes of a second copy of the response, which is then dropped.
export async function loadModule(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
  const copy = response.clone();
  const compiling = WebAssembly.compileStreaming(response);
  const reader = copy.body.getReader();
  let head = new Uint8Array(0);
  let limits;
  try {
    while (!limits) {
      const { done, value } = await reader.read();
      if (done) throw new Error(`${url}: the module imports no memory`);
      const grown = new Uint8Array(head.length + value.length);
      grown.set(head);
      grown.set(value, head.length);
      head = grown;
      try {
        limits = memoryImport(head);
      } catch (error) {
        if (error !== INCOMPLETE) throw error;
      }
    }
  } finally {
    reader.cancel().catch(() => {});
  }
  return { module: await compiling, limits };
}

// The memory one core's threads may take (their 16 MiB stacks and work) in the shared memory.
const MEMORY_PER_CORE = 128 << 20;

// The cores the server may count on (`HYBRID_CORES`; WASI tells it none): the machine's
// (`navigator.hardwareConcurrency`, under Node `os.availableParallelism()`), at most one per
// `MEMORY_PER_CORE` of the memory's `maximum` pages, so the server's worker pools fit in it.
export function hostCores(maximum) {
  const machine = Math.floor(Number(globalThis.navigator?.hardwareConcurrency));
  const cores = Number.isFinite(machine) && machine >= 1 ? machine : 1;
  return Math.max(1, Math.min(cores, Math.floor((maximum * 65536) / MEMORY_PER_CORE)));
}

// Starts the server: the module in `bytes`, or compiled (`module` with its `limits` from
// `loadModule`). `maximum` caps the memory (pages, at most the module's own maximum).
// `spawn(kind)` starts `kernel.js` or `thread.js` as a worker, `channel()` makes a pair of
// message ports. `storage` is the backend of the root folder, `mounts` ([{ at, storage }])
// more backends under folders of it. `args` follow the program name (`['settings', 'get']`
// runs the settings mode instead of the server). Calls `onOutput(text, stream)` with the
// console output, `onEvent(object)` with each status event (`{event: 'ready'}`, …, see
// `src/events.rs`) and `onExit(code, error)` once when it ended.
export async function startServer({ bytes, module, limits, maximum, spawn, channel, storage, mounts, env, args = [], gateway, preferredGateway, apiRelay, onOutput, onEvent = () => {}, onExit }) {
  if (!module) {
    module = await WebAssembly.compile(bytes);
    limits = memoryImport(bytes);
  }
  const ceiling = limits.maximum ?? 16384;
  maximum = Math.max(limits.initial, Math.min(maximum ?? ceiling, ceiling));
  const memory = new WebAssembly.Memory({ initial: limits.initial, maximum, shared: true });
  // Threads std starts without a size (`thread::scope`) get 1 MiB on WASI, and WebAssembly has
  // no guard page below a stack: an overflow silently overwrites the heap. They get the size
  // of the server's own threads (`hybrid_platform::thread::STACK`).
  env = { RUST_MIN_STACK: String(16 << 20), HYBRID_CORES: String(hostCores(maximum)), ...env };
  const ids = new SharedArrayBuffer(4);
  const workers = new Set();
  let ended = false;
  // The answers of the kernel's file calls (`files`), by request id.
  const pending = new Map();
  let requests = 0;

  const kernel = spawn('kernel');
  workers.add(kernel);
  await new Promise((ready, failed) => {
    onMessage(kernel, (message) => {
      if (message.ready) ready();
      else if (message.out !== undefined) onOutput(message.out, message.stream);
      else if (message.event !== undefined) onEvent(JSON.parse(message.event));
      else if (message.answer) {
        const { id, result, error } = message.answer;
        const call = pending.get(id);
        pending.delete(id);
        if (call) error === undefined ? call.resolve(result) : call.reject(Object.assign(new Error(error.message), error));
      }
    });
    if (kernel.addEventListener) kernel.addEventListener('error', failed);
    else if (kernel.on) kernel.on('error', failed);
    kernel.postMessage({ init: { memory, storage, mounts: mounts ?? [], gateway, preferredGateway, apiRelay } });
  });

  function end(code, error) {
    if (ended) return;
    ended = true;
    for (const worker of workers) worker.terminate();
    workers.clear();
    for (const call of pending.values()) call.reject(new Error('the server ended'));
    pending.clear();
    onExit(code, error);
  }

  function startThread(tid, arg) {
    const [kernelSide, threadSide] = channel();
    kernel.postMessage({ thread: kernelSide }, [kernelSide]);
    const worker = spawn('thread');
    workers.add(worker);
    onMessage(worker, (message) => {
      if (message.spawn) startThread(message.spawn.tid, message.spawn.arg);
      else if (message.exit !== undefined) end(message.exit, message.error);
      else if (message.done !== undefined) {
        workers.delete(worker);
        worker.terminate();
      }
    });
    const failed = (error) => end(134, String(error && (error.stack || error.message) ? error.stack || error.message : error));
    if (worker.addEventListener) worker.addEventListener('error', failed);
    else if (worker.on) worker.on('error', failed);
    worker.postMessage(
      { module, memory, kernel: threadSide, tid, arg, argv: ['hybrid-web', ...args], env, ids },
      [threadSide],
    );
  }

  startThread(0, 0);
  return {
    // Sends a console line.
    send: (line) => kernel.postMessage({ stdin: `${line}\n` }),
    // Stops the server like `/stop`.
    stop: () => kernel.postMessage({ stdin: 'stop\n' }),
    // Ends every worker at once (the world is not saved).
    kill: () => end(137, 'killed'),
    // Reads the server's files through the kernel, which holds them open while it runs:
    // `files('list', path)` the entries of a folder ([{ name, type }]), `files('stat', path)`
    // ({ type, size, mtimeMs } or null), `files('read', path, at, length)` bytes.
    files: (op, ...args) => {
      if (ended) return Promise.reject(new Error('the server ended'));
      const id = ++requests;
      return new Promise((resolve, reject) => {
        pending.set(id, { resolve, reject });
        kernel.postMessage({ files: { id, op, args } });
      });
    },
  };
}
