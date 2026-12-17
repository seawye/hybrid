// The server's files in a folder of the machine, for the host's tests under Node. Same API as
// `storage-opfs.js`.

import fs from 'node:fs';
import nodePath from 'node:path';

const ERRNO = {
  ENOENT: 44, EEXIST: 20, ENOTDIR: 54, EISDIR: 31, ENOTEMPTY: 55, EACCES: 2, EBUSY: 10, ENOSPC: 51,
};

function attempt(work) {
  try {
    return work();
  } catch (error) {
    throw Object.assign(new Error(error.message), { errno: ERRNO[error.code] ?? 29 });
  }
}

export async function create(options) {
  const root = options.root;
  fs.mkdirSync(root, { recursive: true });
  const real = (path) => nodePath.join(root, path);
  return {
    async stat(path) {
      try {
        const stat = fs.statSync(real(path));
        return { type: stat.isDirectory() ? 'dir' : 'file', size: stat.size, mtimeMs: stat.mtimeMs };
      } catch (error) {
        if (error.code === 'ENOENT' || error.code === 'ENOTDIR') return null;
        throw attempt(() => {
          throw error;
        });
      }
    },
    async open(path, { create = false, truncate = false } = {}) {
      const flags = fs.constants.O_RDWR | (create ? fs.constants.O_CREAT : 0) | (truncate ? fs.constants.O_TRUNC : 0);
      const fd = attempt(() => fs.openSync(real(path), flags, 0o644));
      return {
        read: (buffer, at) => fs.readSync(fd, buffer, 0, buffer.length, at),
        write: (buffer, at) => fs.writeSync(fd, buffer, 0, buffer.length, at),
        size: () => fs.fstatSync(fd).size,
        truncate: (size) => fs.ftruncateSync(fd, size),
        flush: () => fs.fsyncSync(fd),
        close: () => fs.closeSync(fd),
      };
    },
    async mkdir(path) {
      attempt(() => fs.mkdirSync(real(path)));
    },
    async rmdir(path) {
      attempt(() => fs.rmdirSync(real(path)));
    },
    async unlink(path) {
      attempt(() => fs.unlinkSync(real(path)));
    },
    async rename(from, to) {
      attempt(() => fs.renameSync(real(from), real(to)));
    },
    async readdir(path) {
      return attempt(() => fs.readdirSync(real(path), { withFileTypes: true }))
        .map((e) => ({ name: e.name, type: e.isDirectory() ? 'dir' : 'file' }))
        .sort((a, b) => (a.name < b.name ? -1 : 1));
    },
  };
}
