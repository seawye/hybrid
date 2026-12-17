// The browser end-to-end test (`cargo xtask web --e2e`): through the runtime API only, as a
// page uses it, a server is created and started with its tunnel on a local test relay
// (`?gateway=`, `?relay=`, `?fp=`); its tunnel address goes to the test (`POST /e2e/address`),
// which lets a bot join through the relay. While the bot is on, the server is exported as a
// ZIP (behind the save barrier), then stopped; the archive is imported into a second server,
// which must start from it with the same files. Archives with paths outside their folder or
// without a world are refused. The console goes to `POST /e2e/log`, the result to
// `POST /e2e/result`: { steps: { name: { ok, secs, error } }, error }.

import * as rt from '../runtime.js';
import * as store from '../store.js';
import { ZipReader, ZipWriter } from '../zip.js';

const q = new URLSearchParams(location.search);
const report = (path, body) => fetch(path, { method: 'POST', body }).catch(() => {});
const steps = {};

async function step(name, work) {
  const started = performance.now();
  report('/e2e/log', `[e2e] step: ${name}\n`);
  try {
    const result = await work();
    steps[name] = { ok: true, secs: Number(((performance.now() - started) / 1000).toFixed(1)) };
    return result;
  } catch (error) {
    steps[name] = { ok: false, error: `${error.code ? `[${error.code}] ` : ''}${error.message || error}` };
    throw error;
  }
}

// Starts the server `id` and resolves with its session, a promise of its exit code, and a
// wait for console text.
async function run(id, tag) {
  let output = '';
  const waiters = new Set();
  let exited;
  const exit = new Promise((resolve) => {
    exited = resolve;
  });
  const until = (pattern) => new Promise((resolve) => {
    const check = () => {
      const match = output.match(pattern);
      if (match) {
        waiters.delete(check);
        resolve(match);
      }
      return match;
    };
    if (!check()) waiters.add(check);
  });
  const session = await rt.start(id, {
    eulaAccepted: true,
    memoryMiB: 2048,
    onOutput: (text) => {
      report('/e2e/log', `[${tag}] ${text}`);
      output += text;
      for (const check of [...waiters]) check();
    },
    onEvent: (event) => {
      report('/e2e/log', `[${tag}] [event] ${JSON.stringify(event)}\n`);
      if (event && typeof event.address === 'string' && event.address) {
        output += `\n[event] players join ${event.address} (\n`;
        for (const check of [...waiters]) check();
      }
    },
    onExit: (code, error) => exited({ code, error }),
  });
  return { session, exit, until };
}

async function stop(running) {
  running.session.stop();
  const { code, error } = await running.exit;
  if (code !== 0) throw new Error(`exit code ${code} ${error ?? ''}`);
}

// The files of the server `id` in the origin's storage ([{ path, size }]).
async function serverFiles(id) {
  const root = await store.opfsRoot();
  const servers = await store.folderAt(root, 'hybrid/servers');
  const meta = JSON.parse(await (await (await servers.getFileHandle(`${id}.json`)).getFile()).text());
  return store.walk(store.handleSource(await store.folderAt(servers, meta.folder)));
}

// A ZIP in memory with the files `entries` ({ name: text }).
async function archive(entries) {
  const parts = [];
  const zip = new ZipWriter(new WritableStream({ write: (chunk) => parts.push(chunk.slice()) }));
  for (const [name, text] of Object.entries(entries)) {
    const bytes = new TextEncoder().encode(text);
    await zip.add(name, { size: bytes.length, stream: new Blob([bytes]).stream() });
  }
  await zip.close();
  return new File(parts, 'test.zip');
}

async function refused(id, file, code) {
  try {
    await rt.zip.importFrom(id, file);
  } catch (error) {
    if (!code || error.code === code) return;
    throw error;
  }
  throw new Error('the archive was imported');
}

async function main() {
  const support = await step('support', async () => {
    const result = await rt.support();
    if (result.missing.length) throw new Error(`missing: ${result.missing.join(', ')}`);
    return result;
  });
  report('/e2e/log', `[e2e] support ${JSON.stringify(support)}\n`);
  rt.configure({
    gateway: q.get('gateway'),
    apiRelay: '',
    env: {
      HYBRID_WEB_TEST: '1',
      HYBRID_TUNNEL__ENABLED: 'true',
      HYBRID_TUNNEL__RELAY: q.get('relay'),
      HYBRID_TUNNEL__RELAY_FINGERPRINT: q.get('fp'),
    },
  });
  for (const old of await rt.servers.list()) await rt.servers.remove(old.id);

  const first = await step('create', async () => {
    const server = await rt.servers.create({ name: 'e2e' });
    // The test bot has no Microsoft account.
    await store.writeText(`hybrid/servers/${server.id}/server.properties`, 'online-mode=false\nview-distance=4\nsimulation-distance=4\n');
    return server;
  });
  await step('settings', async () => {
    await rt.settings.set(first.id, { motd: 'e2e test', 'max-players': 5 });
    const values = await rt.settings.get(first.id);
    if (values.motd !== 'e2e test' || Number(values['max-players']) !== 5) throw new Error(`settings: ${JSON.stringify(values)}`);
  });
  const running = await step('start', async () => {
    const r = await run(first.id, 'first');
    await r.until(/Done \(/);
    return r;
  });
  await step('bot joins through the relay', async () => {
    const [, address] = await running.until(/players join (\S+) \(/);
    report('/e2e/address', address);
    await running.until(/logged in with entity id|joined the game/);
  });
  await step('second server refused while one runs', async () => {
    const other = await rt.servers.create({ name: 'other' });
    try {
      await rt.start(other.id, { eulaAccepted: true });
      throw new Error('a second server started');
    } catch (error) {
      if (error.code !== 'another-running') throw error;
    } finally {
      await rt.servers.remove(other.id);
    }
  });
  const exported = await step('export while running', async () => {
    const file = await rt.zip.exportFile(first.id, { what: 'server' });
    const names = (await new ZipReader(file).entries()).map((e) => e.path);
    for (const name of ['server.properties', 'world/level.dat']) {
      if (!names.includes(name)) throw new Error(`the export lacks ${name}`);
    }
    return file;
  });
  await step('stop', () => stop(running));

  const second = await step('import', async () => {
    const server = await rt.servers.create({ name: 'e2e import' });
    const result = await rt.zip.importFrom(server.id, exported);
    if (result.kind !== 'server') throw new Error(`imported as ${result.kind}`);
    const entries = await new ZipReader(exported).entries();
    const files = new Map((await serverFiles(server.id)).map((f) => [f.path, f.size]));
    for (const entry of entries) {
      if (files.get(entry.path) !== entry.size) throw new Error(`${entry.path}: ${files.get(entry.path)} bytes, the archive has ${entry.size}`);
    }
    if (files.size !== entries.length) throw new Error(`${files.size} files, the archive has ${entries.length}`);
    return server;
  });
  await step('imported server starts', async () => {
    const r = await run(second.id, 'imported');
    await r.until(/Done \(/);
    await stop(r);
  });
  await step('unsafe archives refused', async () => {
    await refused(second.id, await archive({ '../evil/level.dat': 'x' }));
    await refused(second.id, await archive({ 'readme.txt': 'x' }), 'no-world');
  });
  await step('remove', async () => {
    await rt.servers.remove(first.id);
    await rt.servers.remove(second.id);
    if ((await rt.servers.list()).length) throw new Error('servers are left');
  });
  return { steps };
}

main().then(
  (result) => report('/e2e/result', JSON.stringify(result)),
  (error) => report('/e2e/result', JSON.stringify({ steps, error: String(error && (error.stack || error)) })),
);
