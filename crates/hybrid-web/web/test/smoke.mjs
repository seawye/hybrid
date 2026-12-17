// Starts the web shell under Node with the server folder in a folder of the machine, waits until
// the server is up, stops it and checks that it ended cleanly: the JavaScript host serves the
// real module (threads, files, polling, HTTP for the Vanilla data).
//
//   node test/smoke.mjs <hybrid-web.wasm> <server folder> [seconds]

import fs from 'node:fs';
import { MessageChannel, Worker } from 'node:worker_threads';

import { startServer } from '../host.js';

const [wasm, folder, seconds = '600'] = process.argv.slice(2);
if (!wasm || !folder) {
  console.error('usage: node test/smoke.mjs <hybrid-web.wasm> <server folder> [seconds]');
  process.exit(2);
}

const deadline = setTimeout(() => {
  console.error(`\nsmoke: the server did not start and stop within ${seconds} s`);
  process.exit(1);
}, Number(seconds) * 1000);

const started = performance.now();
let stopping = false;
let output = '';
const server = await startServer({
  bytes: new Uint8Array(fs.readFileSync(wasm)),
  spawn: (kind) => new Worker(new URL(`../${kind}.js`, import.meta.url)),
  channel: () => {
    const c = new MessageChannel();
    return [c.port1, c.port2];
  },
  storage: { module: new URL('../storage-node.js', import.meta.url).href, root: folder },
  env: {
    HYBRID_DIR: '/server',
    HYBRID_LISTEN_FD: '4',
    HYBRID_EULA: 'true',
    TMPDIR: '/tmp',
  },
  onOutput: (text) => {
    process.stdout.write(text);
    output += text;
    if (!stopping && /Done \(/.test(output)) {
      stopping = true;
      console.error(`\nsmoke: Done after ${((performance.now() - started) / 1000).toFixed(1)} s`);
      server.stop();
    }
  },
  onExit: (code, error) => {
    clearTimeout(deadline);
    if (error) console.error(`\nsmoke: ${error}`);
    const ok = code === 0 && stopping;
    console.error(`\nsmoke: the server ended with exit code ${code}${ok ? ' after a clean stop' : ''}`);
    process.exit(ok ? 0 : 1);
  },
});
