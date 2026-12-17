// The smoke test in a real browser (`cargo xtask web --smoke-browser`): starts the server twice
// in the tab's origin private file system, the first time in an empty folder (the Vanilla data
// is downloaded), the second time in the folder the first left; stops it after "Done" each time.
// The console output goes to the page's server (`POST /smoke/log`), the times to "Done" and the
// exit codes at the end (`POST /smoke/result`).

import { startServer } from '../host.js';

const ROOT = 'hybrid-smoke';
const RUNS = 2;
const report = (path, body) => fetch(path, { method: 'POST', body }).catch(() => {});

function run(bytes) {
  const started = performance.now();
  return new Promise((resolve, reject) => {
    let output = '';
    let done = null;
    let server = null;
    startServer({
      bytes,
      spawn: (kind) => new Worker(new URL(`../${kind}.js`, import.meta.url), { type: 'module' }),
      channel: () => {
        const c = new MessageChannel();
        return [c.port1, c.port2];
      },
      storage: { module: new URL('../storage-opfs.js', import.meta.url).href, root: ROOT },
      env: {
        HYBRID_DIR: '/server',
        HYBRID_LISTEN_FD: '4',
        HYBRID_EULA: 'true',
        TMPDIR: '/tmp',
        // The startup phases' times (logged at debug level).
        HYBRID_LOG: 'debug',
      },
      onOutput: (text) => {
        report('/smoke/log', text);
        output += text;
        if (done === null && /Done \(/.test(output)) {
          done = (performance.now() - started) / 1000;
          server?.stop();
        }
      },
      onExit: (code, error) => resolve({ code, error: error ?? null, done }),
    }).then((s) => {
      server = s;
      if (done !== null) s.stop();
    }, reject);
  });
}

async function main() {
  const root = await navigator.storage.getDirectory();
  await root.removeEntry(ROOT, { recursive: true }).catch(() => {});
  const bytes = new Uint8Array(await (await fetch('../hybrid-web.wasm')).arrayBuffer());
  const runs = [];
  for (let i = 0; i < RUNS; i++) runs.push(await run(bytes));
  await root.removeEntry(ROOT, { recursive: true }).catch(() => {});
  return { runs, cores: navigator.hardwareConcurrency };
}

main().then(
  (result) => report('/smoke/result', JSON.stringify(result)),
  (error) => report('/smoke/result', JSON.stringify({ error: String(error && (error.stack || error)) })),
);
