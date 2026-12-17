// The server's files in the tab's origin private file system (OPFS): folders are directory
// handles, an open file is a synchronous access handle (positional reads and writes, as the
// region files need; only workers get them). Every function throws errors with a WASI `errno`.

import { E } from './wasi.js';

const ERRNO = {
  NotFoundError: E.NOENT,
  TypeMismatchError: E.NOTDIR,
  InvalidModificationError: E.NOTEMPTY,
  NoModificationAllowedError: E.BUSY,
  QuotaExceededError: E.NOSPC,
  NotAllowedError: E.ACCES,
  SecurityError: E.ACCES,
};

function wrap(error, otherwise = E.IO) {
  const errno = ERRNO[error && error.name] ?? otherwise;
  return Object.assign(new Error(`${error && error.name}: ${error && error.message}`), { errno });
}

async function attempt(work, mismatch) {
  try {
    return await work();
  } catch (error) {
    if (error && error.name === 'TypeMismatchError' && mismatch !== undefined) {
      throw Object.assign(new Error('type mismatch'), { errno: mismatch });
    }
    throw error && typeof error.errno === 'number' ? error : wrap(error);
  }
}

export async function create(options = {}) {
  let root = await navigator.storage.getDirectory();
  for (const part of (options.root || '').split('/').filter(Boolean)) {
    root = await root.getDirectoryHandle(part, { create: true });
  }

  // The folder `path` names.
  async function folder(path) {
    let dir = root;
    for (const part of path.split('/').filter(Boolean)) {
      dir = await attempt(() => dir.getDirectoryHandle(part), E.NOTDIR);
    }
    return dir;
  }

  // The folder that holds `path`, and its last name.
  async function parent(path) {
    const parts = path.split('/').filter(Boolean);
    const name = parts.pop();
    if (name === undefined) throw Object.assign(new Error('root'), { errno: E.BUSY });
    return { dir: await folder(parts.join('/')), name };
  }

  async function kind(dir, name) {
    try {
      await dir.getFileHandle(name);
      return 'file';
    } catch (error) {
      if (error && error.name === 'TypeMismatchError') return 'dir';
      if (error && error.name === 'NotFoundError') return null;
      throw wrap(error);
    }
  }

  async function copyTree(from, toDir, name) {
    if (from.kind === 'file') {
      const data = new Uint8Array(await (await from.getFile()).arrayBuffer());
      const target = await toDir.getFileHandle(name, { create: true });
      const writable = await target.createWritable();
      await writable.write(data);
      await writable.close();
      return;
    }
    const dir = await toDir.getDirectoryHandle(name, { create: true });
    for await (const [child, handle] of from.entries()) await copyTree(handle, dir, child);
  }

  return {
    async stat(path) {
      if (!path) return { type: 'dir', size: 0, mtimeMs: Date.now() };
      let place;
      try {
        place = await parent(path);
      } catch (error) {
        if (error.errno === E.NOENT || error.errno === E.NOTDIR) return null;
        throw error;
      }
      const type = await kind(place.dir, place.name);
      if (type !== 'file') return type && { type, size: 0, mtimeMs: Date.now() };
      const file = await attempt(async () => (await place.dir.getFileHandle(place.name)).getFile());
      return { type, size: file.size, mtimeMs: file.lastModified };
    },

    async open(path, { create = false, truncate = false } = {}) {
      const { dir, name } = await parent(path);
      const handle = await attempt(() => dir.getFileHandle(name, { create }), E.ISDIR);
      const access = await attempt(() => handle.createSyncAccessHandle());
      if (truncate) access.truncate(0);
      return {
        read: (buffer, at) => access.read(buffer, { at }),
        write: (buffer, at) => access.write(buffer, { at }),
        size: () => access.getSize(),
        truncate: (size) => access.truncate(size),
        flush: () => access.flush(),
        close: () => access.close(),
      };
    },

    async mkdir(path) {
      const { dir, name } = await parent(path);
      if (await kind(dir, name)) throw Object.assign(new Error('exists'), { errno: E.EXIST });
      await attempt(() => dir.getDirectoryHandle(name, { create: true }));
    },

    async rmdir(path) {
      const { dir, name } = await parent(path);
      await attempt(() => dir.getDirectoryHandle(name), E.NOTDIR);
      await attempt(() => dir.removeEntry(name));
    },

    async unlink(path) {
      const { dir, name } = await parent(path);
      await attempt(() => dir.getFileHandle(name), E.ISDIR);
      await attempt(() => dir.removeEntry(name));
    },

    async rename(from, to) {
      const source = await parent(from);
      const target = await parent(to);
      const type = await kind(source.dir, source.name);
      if (!type) throw Object.assign(new Error('missing'), { errno: E.NOENT });
      const existing = await kind(target.dir, target.name);
      if (existing === 'dir' && type === 'file') throw Object.assign(new Error('dir'), { errno: E.ISDIR });
      if (existing) await attempt(() => target.dir.removeEntry(target.name, { recursive: existing === 'dir' }));
      const handle = type === 'file'
        ? await source.dir.getFileHandle(source.name)
        : await source.dir.getDirectoryHandle(source.name);
      if (type === 'file' && typeof handle.move === 'function') {
        await attempt(() => handle.move(target.dir, target.name));
        return;
      }
      await attempt(() => copyTree(handle, target.dir, target.name));
      await attempt(() => source.dir.removeEntry(source.name, { recursive: true }));
    },

    async readdir(path) {
      const dir = await folder(path);
      const list = [];
      for await (const [name, handle] of dir.entries()) {
        list.push({ name, type: handle.kind === 'directory' ? 'dir' : 'file' });
      }
      return list.sort((a, b) => (a.name < b.name ? -1 : 1));
    },
  };
}
