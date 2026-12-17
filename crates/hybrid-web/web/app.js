// The developer page (`cargo xtask web --serve`): every call of the runtime API (`runtime.js`)
// behind plain controls. The product page lives on the website and uses the same API.

import * as rt from './runtime.js';

const $ = (id) => document.getElementById(id);
const params = new URLSearchParams(location.search);
let session = null;

function print(text) {
  const out = $('console');
  const atEnd = out.scrollTop + out.clientHeight >= out.scrollHeight - 4;
  out.append(text);
  if (out.textContent.length > 400000) out.textContent = out.textContent.slice(-300000);
  if (atEnd) out.scrollTop = out.scrollHeight;
}

const selected = () => $('server').value;

async function refresh() {
  const list = await rt.servers.list();
  const keep = selected();
  $('server').replaceChildren(...list.map((s) => {
    const option = new Option(`${s.name} (${s.id})${s.running ? ' – running' : ''}${s.folder ? ` – folder ${s.folder.name}` : ''}`, s.id);
    option.selected = s.id === keep;
    return option;
  }));
  controls();
}

function controls() {
  const has = Boolean(selected());
  const on = session !== null;
  $('start').disabled = on || !has || !$('eula').checked;
  $('stop').disabled = !on;
  $('line').disabled = !on;
  for (const id of ['rename', 'remove', 'import', 'attach', 'detach', 'settings']) $(id).disabled = on || !has;
  for (const id of ['export-server', 'export-world', 'sync']) $(id).disabled = !has;
}

// Runs a click's work, prints its failure, refreshes the list.
const act = (work) => async (event) => {
  try {
    await work(event);
  } catch (error) {
    print(`${error.code ? `[${error.code}] ` : ''}${error.message}\n`);
  }
  await refresh().catch(() => {});
};

async function start() {
  if ((await rt.folder.status(selected())).permission === 'prompt') await rt.folder.permit(selected());
  $('console').textContent = '';
  const check = await rt.tunnel.captcha(selected());
  if (check) {
    $('captcha-link').href = check.url;
    $('captcha').hidden = false;
    window.open(check.url, '_blank', 'noopener,width=480,height=640');
    const solved = await check.solved().finally(() => {
      $('captcha').hidden = true;
    });
    if (!solved) {
      print('The check was not completed; press Start to try again.\n');
      return;
    }
  }
  const memoryMiB = Number($('memory').value) || undefined;
  print(`Starting with ${JSON.stringify(rt.defaults({ memoryMiB }))}\n`);
  session = await rt.start(selected(), {
    eulaAccepted: $('eula').checked,
    memoryMiB,
    tunnelTicket: check?.ticket,
    onOutput: print,
    onEvent: (event) => print(`[event] ${JSON.stringify(event)}\n`),
    onExit: (code, error) => {
      print(`\nThe server ended (exit code ${code})${error ? `: ${error}` : ''}.\n`);
      session = null;
      refresh();
    },
  });
}

async function exportServer(what) {
  const id = selected();
  if (globalThis.showSaveFilePicker) {
    const handle = await showSaveFilePicker({ suggestedName: `hybrid-${what}.zip` });
    const bytes = await rt.zip.exportTo(id, await handle.createWritable(), { what });
    print(`Exported ${bytes} bytes of files.\n`);
    return;
  }
  const file = await rt.zip.exportFile(id, { what });
  const link = document.createElement('a');
  link.href = URL.createObjectURL(file);
  link.download = file.name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60000);
}

async function init() {
  const support = await rt.support();
  if (!support.ok) {
    $('unsupported').textContent = `This browser cannot run the server here: ${JSON.stringify(support)}`;
    $('unsupported').hidden = false;
    $('setup').hidden = true;
    return;
  }
  if (rt.developer) {
    rt.configure({
      gateway: params.get('gateway') ?? undefined,
      apiRelay: params.get('api-relay') ?? undefined,
      captcha: params.get('captcha') ?? undefined,
    });
  }
  $('attach').hidden = $('detach').hidden = !support.folder;
  $('eula').addEventListener('change', controls);
  $('server').addEventListener('change', controls);
  $('create').addEventListener('click', act(async () => {
    await rt.storage.persist();
    const created = await rt.servers.create({ name: prompt('Name of the new server', 'My server') || 'My server' });
    await refresh();
    $('server').value = created.id;
  }));
  $('rename').addEventListener('click', act(() => rt.servers.rename(selected(), prompt('New name') || 'My server')));
  $('remove').addEventListener('click', act(async () => {
    if (confirm('Remove this server and all its files from the browser?')) await rt.servers.remove(selected());
  }));
  $('settings').addEventListener('click', act(async () => {
    const current = await rt.settings.get(selected());
    const changed = prompt('Settings (JSON)', JSON.stringify(current));
    if (changed) await rt.settings.set(selected(), JSON.parse(changed));
  }));
  $('start').addEventListener('click', act(start));
  $('stop').addEventListener('click', () => session && session.stop());
  $('export-server').addEventListener('click', act(() => exportServer('server')));
  $('export-world').addEventListener('click', act(() => exportServer('world')));
  $('import').addEventListener('change', act(async (event) => {
    const file = event.target.files[0];
    event.target.value = '';
    if (file && confirm('Replace the server\'s files with the archive?')) print(`Imported ${JSON.stringify(await rt.zip.importFrom(selected(), file))}\n`);
  }));
  $('attach').addEventListener('click', act(async () => {
    print(`Attached ${JSON.stringify(await rt.folder.attach(selected(), await showDirectoryPicker({ mode: 'readwrite' })))}\n`);
  }));
  $('detach').addEventListener('click', act(() => rt.folder.detach(selected())));
  $('sync').addEventListener('click', act(async () => print(`Synced ${JSON.stringify(await rt.folder.sync(selected()))}\n`)));
  $('command').addEventListener('submit', (event) => {
    event.preventDefault();
    const line = $('line').value.trim();
    if (line && session) {
      print(`> ${line}\n`);
      session.send(line);
    }
    $('line').value = '';
  });
  addEventListener('beforeunload', (event) => {
    if (session) event.preventDefault();
  });
  await refresh();
}

init().catch((error) => print(`The page failed: ${error.stack || error}\n`));
