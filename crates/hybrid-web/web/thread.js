// A thread of the server: one instance of the WebAssembly module on the shared memory. The main
// thread runs `_start`, every other one `wasi_thread_start`. Calls that touch descriptors go to
// the kernel worker, which owns them: the thread posts the call and waits on its control block
// until the kernel answered. The clocks, random bytes, the arguments and the environment are
// answered here.

import { CALLS, CTL_ARGS, CTL_BYTES, E, EVENT, nowNanos, onMessage, parentPort, utf8 } from './wasi.js';

const port = await parentPort();
let started = false;
onMessage(port, (message) => {
  if (!started && message && message.module) {
    started = true;
    run(message);
  }
});
if (port.workerData && port.workerData.module) {
  started = true;
  run(port.workerData);
}

function run({ module, memory, kernel, tid, arg, argv, env, ids }) {
  const ctlBuffer = new SharedArrayBuffer(CTL_BYTES);
  const ctl = new Int32Array(ctlBuffer);
  const ctlArgs = new BigInt64Array(ctlBuffer);
  const sleeper = new Int32Array(new SharedArrayBuffer(4));
  const tids = new Int32Array(ids);
  kernel.postMessage({ ctl: ctlBuffer, tid });
  const numbers = new Map(CALLS.map((name, i) => [name, i]));
  const view = () => new DataView(memory.buffer);
  const bytes = () => new Uint8Array(memory.buffer);
  const argBytes = argv.map((a) => utf8(a + '\0'));
  const envBytes = Object.entries(env).map(([k, v]) => utf8(`${k}=${v}\0`));

  // Asks the kernel and waits for its answer.
  function call(name, ...values) {
    ctl[1] = numbers.get(name);
    for (let i = 0; i < values.length && i < CTL_ARGS; i++) {
      const v = values[i];
      ctlArgs[1 + i] = typeof v === 'bigint' ? v : BigInt(v);
    }
    Atomics.store(ctl, 0, 1);
    kernel.postMessage(0);
    while (Atomics.wait(ctl, 0, 1) === 'ok' && Atomics.load(ctl, 0) === 1) {}
    const result = ctl[1];
    Atomics.store(ctl, 0, 0);
    return result;
  }

  function strings(list, pointers, buffer) {
    const v = view();
    const b = bytes();
    let at = buffer >>> 0;
    list.forEach((s, i) => {
      v.setUint32((pointers >>> 0) + i * 4, at, true);
      b.set(s, at);
      at += s.length;
    });
    return E.SUCCESS;
  }

  function sizes(list, count, size) {
    const v = view();
    v.setUint32(count >>> 0, list.length, true);
    v.setUint32(size >>> 0, list.reduce((n, s) => n + s.length, 0), true);
    return E.SUCCESS;
  }

  // Waits for clock subscriptions here; anything with a descriptor goes to the kernel.
  function pollOneoff(inPtr, outPtr, count, neventsPtr) {
    const v = view();
    const subs = [];
    for (let i = 0; i < count; i++) {
      const at = (inPtr >>> 0) + i * 48;
      const tag = v.getUint8(at + 8);
      if (tag !== EVENT.CLOCK) return call('poll_oneoff', inPtr, outPtr, count, neventsPtr);
      const timeout = v.getBigUint64(at + 24, true);
      const absolute = (v.getUint16(at + 40, true) & 1) === 1;
      const due = absolute ? timeout : nowNanos() + timeout;
      subs.push({ userdata: v.getBigUint64(at, true), due });
    }
    if (subs.length === 0) return E.INVAL;
    subs.sort((a, b) => (a.due < b.due ? -1 : a.due > b.due ? 1 : 0));
    const first = subs[0];
    for (;;) {
      const left = Number(first.due - nowNanos()) / 1e6;
      if (left <= 0) break;
      Atomics.wait(sleeper, 0, 0, left);
    }
    const out = outPtr >>> 0;
    const w = view();
    w.setBigUint64(out, first.userdata, true);
    w.setUint16(out + 8, E.SUCCESS, true);
    w.setUint8(out + 10, EVENT.CLOCK);
    w.setUint32(neventsPtr >>> 0, 1, true);
    return E.SUCCESS;
  }

  const forward = (name) => (...values) => call(name, ...values);
  const wasi = Object.fromEntries(CALLS.filter((n) => !n.startsWith('web_')).map((n) => [n, forward(n)]));
  Object.assign(wasi, {
    args_get: (p, b) => strings(argBytes, p, b),
    args_sizes_get: (c, s) => sizes(argBytes, c, s),
    environ_get: (p, b) => strings(envBytes, p, b),
    environ_sizes_get: (c, s) => sizes(envBytes, c, s),
    clock_res_get: (id, ptr) => {
      view().setBigUint64(ptr >>> 0, 1000n, true);
      return E.SUCCESS;
    },
    clock_time_get: (id, precision, ptr) => {
      view().setBigUint64(ptr >>> 0, nowNanos(), true);
      return E.SUCCESS;
    },
    random_get: (ptr, len) => {
      const b = bytes();
      for (let at = 0; at < len; at += 65536) {
        const part = new Uint8Array(Math.min(65536, len - at));
        crypto.getRandomValues(part);
        b.set(part, (ptr >>> 0) + at);
      }
      return E.SUCCESS;
    },
    sched_yield: () => E.SUCCESS,
    proc_raise: () => E.NOSYS,
    proc_exit: (code) => {
      port.postMessage({ exit: code >>> 0 });
      for (;;) Atomics.wait(sleeper, 0, 0);
    },
    poll_oneoff: pollOneoff,
  });
  const imports = {
    env: { memory },
    wasi_snapshot_preview1: wasi,
    wasi: {
      'thread-spawn': (startArg) => {
        const id = Atomics.add(tids, 0, 1) + 1;
        port.postMessage({ spawn: { tid: id, arg: startArg } });
        return id;
      },
    },
    hybrid_web: {
      connect: (host, len, portNumber, fdPtr) => call('web_connect', host, len, portNumber, fdPtr),
      http: (req, reqLen, head, headCap, headLen, body) =>
        call('web_http', req, reqLen, head, headCap, headLen, body),
      event: (json, len) => call('web_event', json, len),
    },
  };
  WebAssembly.instantiate(module, imports).then((instance) => {
    try {
      if (tid === 0) {
        instance.exports._start();
        port.postMessage({ exit: 0 });
      } else {
        instance.exports.wasi_thread_start(tid, arg);
        port.postMessage({ done: tid });
      }
    } catch (error) {
      port.postMessage({ exit: 134, error: String(error && error.stack ? error.stack : error) });
    }
  }, (error) => port.postMessage({ exit: 134, error: String(error && error.stack ? error.stack : error) }));
}
