// The runtime's access to files outside a run: the origin private file system (reads in the
// page, writes through `files-worker.js`), a folder the user picked (File System Access), and
// a running server's folder through its kernel. Each is a *source* with the same three calls:
//
//   list(path)   [{ name, type: 'file'|'dir' }]
//   stat(path)   { type, size, mtimeMs } or null
//   stream(path) ReadableStream of the file's bytes

// ----- the writer worker -----

let worker = null;
let requests = 0;
const pending = new Map();

function call(op, ...args) {
  if (!worker) {
    worker = new Worker(new URL('./files-worker.js', import.meta.url), { type: 'module' });
    worker.onmessage = ({ data }) => {
      const request = pending.get(data.id);
      pending.delete(data.id);
      if (!request) return;
      if (data.error) request.reject(storageError(data.error));
      else request.resolve(data.result);
    };
  }
  const id = ++requests;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    worker.postMessage({ id, op, args });
  });
}

function storageError({ name, message }) {
  if (name === 'QuotaExceededError') {
    return Object.assign(new Error('Browser storage is full: export worlds you do not need and remove them.'), { name, code: 'storage-full' });
  }
  return Object.assign(new Error(message), { name });
}

export const probe = () => call('probe');
export const mkdirs = (path) => call('mkdirs', path);
export const remove = (path) => call('remove', path);
export const move = (from, to) => call('move', from, to);
export const writeText = (path, text) => call('writeFile', path, new TextEncoder().encode(text));

// A stream that writes the OPFS file `path` from its start.
export function writeStream(path) {
  let opened = null;
  return new WritableStream({
    async write(chunk) {
      opened ??= call('open', path);
      await opened;
      await call('write', path, chunk);
    },
    async close() {
      opened ??= call('open', path);
      await opened;
      await call('close', path);
    },
    async abort() {
      await call('close', path).catch(() => {});
      await call('remove', path).catch(() => {});
    },
  });
}

// ----- sources -----

// The folder handle `path` names under `root`, or null when it is missing.
export async function folderAt(root, path, create = false) {
  let at = root;
  for (const part of path.split('/').filter(Boolean)) {
    try {
      at = await at.getDirectoryHandle(part, { create });
    } catch (error) {
      if (error.name === 'NotFoundError' || error.name === 'TypeMismatchError') return null;
      throw error;
    }
  }
  return at;
}

export const opfsRoot = () => navigator.storage.getDirectory();

// The file handle `path` names under `root`, or null.
async function fileAt(root, path) {
  const parts = path.split('/').filter(Boolean);
  const name = parts.pop();
  const dir = await folderAt(root, parts.join('/'));
  if (!dir || !name) return null;
  try {
    return await dir.getFileHandle(name);
  } catch (error) {
    if (error.name === 'NotFoundError' || error.name === 'TypeMismatchError') return null;
    throw error;
  }
}

// The folder `root` (a FileSystemDirectoryHandle: OPFS or a folder the user picked).
export function handleSource(root) {
  return {
    async list(path) {
      const dir = await folderAt(root, path);
      if (!dir) return [];
      const list = [];
      for await (const [name, handle] of dir.entries()) list.push({ name, type: handle.kind === 'directory' ? 'dir' : 'file' });
      return list;
    },
    async stat(path) {
      const file = await fileAt(root, path);
      if (!file) return (await folderAt(root, path)) ? { type: 'dir', size: 0, mtimeMs: 0 } : null;
      const data = await file.getFile();
      return { type: 'file', size: data.size, mtimeMs: data.lastModified };
    },
    async stream(path) {
      const file = await fileAt(root, path);
      if (!file) throw new Error(`${path} is missing`);
      return (await file.getFile()).stream();
    },
  };
}

// The folder of a running server (`host.js` `files`): read through its kernel in 1 MiB parts.
export function kernelSource(server) {
  const CHUNK = 1 << 20;
  return {
    list: (path) => server.files('list', path),
    stat: (path) => server.files('stat', path),
    async stream(path) {
      let at = 0;
      return new ReadableStream({
        async pull(controller) {
          const data = await server.files('read', path, at, CHUNK);
          if (data.length === 0) controller.close();
          else {
            at += data.length;
            controller.enqueue(data);
          }
        },
      });
    },
  };
}

// The files under `base` of `source`: [{ path (relative to base), size, mtimeMs }], without
// the folders `skip(path)` refuses.
export async function walk(source, base = '', skip = () => false) {
  const out = [];
  async function visit(rel) {
    const full = [base, rel].filter(Boolean).join('/');
    for (const entry of await source.list(full)) {
      const path = rel ? `${rel}/${entry.name}` : entry.name;
      if (skip(path, entry.type)) continue;
      if (entry.type === 'dir') await visit(path);
      else {
        const stat = await source.stat(base ? `${base}/${path}` : path);
        if (stat && stat.type === 'file') out.push({ path, size: stat.size, mtimeMs: stat.mtimeMs });
      }
    }
  }
  await visit('');
  return out.sort((a, b) => (a.path < b.path ? -1 : 1));
}

// Writes `stream` into the file `path` under the folder handle `root` the user picked
// (`createWritable` writes a copy and replaces the file when it is complete).
export async function writeHandleFile(root, path, stream) {
  const parts = path.split('/').filter(Boolean);
  const name = parts.pop();
  const dir = await folderAt(root, parts.join('/'), true);
  const writable = await (await dir.getFileHandle(name, { create: true })).createWritable();
  await stream.pipeTo(writable);
  return (await (await dir.getFileHandle(name)).getFile()).lastModified;
}

// Removes the file `path` under the folder handle `root`; missing is fine.
export async function removeHandleFile(root, path) {
  const parts = path.split('/').filter(Boolean);
  const name = parts.pop();
  const dir = await folderAt(root, parts.join('/'));
  if (dir) await dir.removeEntry(name).catch((error) => {
    if (error.name !== 'NotFoundError') throw error;
  });
}

// ----- the folder handles the user picked, kept in the origin's IndexedDB -----

function database() {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open('hybrid', 1);
    request.onupgradeneeded = () => request.result.createObjectStore('folders');
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

async function folders(mode, work) {
  const db = await database();
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction('folders', mode);
      const request = work(tx.objectStore('folders'));
      tx.oncomplete = () => resolve(request.result);
      tx.onerror = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}

export const savedFolder = (id) => folders('readonly', (s) => s.get(id));
export const saveFolder = (id, handle) => folders('readwrite', (s) => s.put(handle, id));
export const forgetFolder = (id) => folders('readwrite', (s) => s.delete(id));
