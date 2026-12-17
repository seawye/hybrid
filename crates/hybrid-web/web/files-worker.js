// The runtime's writer of the origin private file system: imports, export temp files, page
// metadata. A worker, because every supported browser writes OPFS files through synchronous
// access handles there (the page's `createWritable` is missing in some). Reads need no worker
// (`File.stream()`). One request at a time: { id, op, args } → { id, result } or { id, error }.
//
//   probe()                 whether synchronous access handles work (the support check)
//   mkdirs(path)            the folder and its parents
//   remove(path)            a file or a folder with everything in it; missing is fine
//   open(path)              a file for writing from its start (created, emptied)
//   write(path, bytes)      appends to a file opened with `open`
//   close(path)             flushes and closes it
//   writeFile(path, bytes)  open + write + close
//   move(from, to)          renames a file or folder (folders are copied, then removed)

const handles = new Map();

async function dir(path, create) {
  let at = await navigator.storage.getDirectory();
  for (const part of path.split('/').filter(Boolean)) at = await at.getDirectoryHandle(part, { create });
  return at;
}

function split(path) {
  const parts = path.split('/').filter(Boolean);
  const name = parts.pop();
  if (!name) throw new Error('no file name');
  return { parent: parts.join('/'), name };
}

async function copy(from, to, name) {
  if (from.kind === 'file') {
    const source = await from.getFile();
    const target = await (await to.getFileHandle(name, { create: true })).createSyncAccessHandle();
    try {
      target.truncate(0);
      let at = 0;
      const reader = source.stream().getReader();
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        at += target.write(value, { at });
      }
      target.flush();
    } finally {
      target.close();
    }
    return;
  }
  const folder = await to.getDirectoryHandle(name, { create: true });
  for await (const [child, handle] of from.entries()) await copy(handle, folder, child);
}

const ops = {
  async probe() {
    const root = await navigator.storage.getDirectory();
    const handle = await root.getFileHandle('.hybrid-probe', { create: true });
    const access = await handle.createSyncAccessHandle();
    access.close();
    await root.removeEntry('.hybrid-probe');
    return true;
  },
  async mkdirs(path) {
    await dir(path, true);
  },
  async remove(path) {
    const { parent, name } = split(path);
    try {
      await (await dir(parent, false)).removeEntry(name, { recursive: true });
    } catch (error) {
      if (error.name !== 'NotFoundError') throw error;
    }
  },
  async open(path) {
    const { parent, name } = split(path);
    const handle = await (await dir(parent, true)).getFileHandle(name, { create: true });
    const access = await handle.createSyncAccessHandle();
    access.truncate(0);
    handles.set(path, { access, at: 0 });
  },
  write(path, bytes) {
    const open = handles.get(path);
    if (!open) throw new Error(`${path} is not open`);
    let done = 0;
    while (done < bytes.length) done += open.access.write(bytes.subarray(done), { at: open.at + done });
    open.at += done;
  },
  close(path) {
    const open = handles.get(path);
    if (!open) return;
    handles.delete(path);
    open.access.flush();
    open.access.close();
  },
  async writeFile(path, bytes) {
    await ops.open(path);
    try {
      ops.write(path, bytes);
    } finally {
      ops.close(path);
    }
  },
  async move(from, to) {
    const source = split(from);
    const target = split(to);
    const sourceDir = await dir(source.parent, false);
    const targetDir = await dir(target.parent, true);
    let handle;
    try {
      handle = await sourceDir.getFileHandle(source.name);
    } catch (error) {
      if (error.name !== 'TypeMismatchError') throw error;
      handle = await sourceDir.getDirectoryHandle(source.name);
    }
    await targetDir.removeEntry(target.name, { recursive: true }).catch(() => {});
    if (typeof handle.move === 'function') {
      try {
        await handle.move(targetDir, target.name);
        return;
      } catch {
        // Folders cannot be moved in every browser: copied below.
      }
    }
    await copy(handle, targetDir, target.name);
    await sourceDir.removeEntry(source.name, { recursive: true });
  },
};

let queue = Promise.resolve();
self.onmessage = ({ data: { id, op, args } }) => {
  queue = queue.then(async () => {
    try {
      self.postMessage({ id, result: await ops[op](...args) });
    } catch (error) {
      self.postMessage({ id, error: { name: error && error.name, message: String(error && error.message) } });
    }
  });
};
