// The constants and record layouts of WASI preview 1 that the host uses, and the small helpers
// both workers share: the RPC between a thread worker and the kernel, and message ports that
// work in the browser and in Node.

export const E = {
  SUCCESS: 0, ACCES: 2, ADDRNOTAVAIL: 4, AGAIN: 6, BADF: 8, BUSY: 10, CONNREFUSED: 14,
  CONNRESET: 15, EXIST: 20, FAULT: 21, INVAL: 28, IO: 29, ISDIR: 31, MFILE: 33,
  NAMETOOLONG: 37, NOENT: 44, NOMEM: 48, NOSPC: 51, NOSYS: 52, NOTCONN: 53, NOTDIR: 54,
  NOTEMPTY: 55, NOTSOCK: 57, NOTSUP: 58, PERM: 63, PIPE: 64, ROFS: 69, SPIPE: 70, TIMEDOUT: 73, XDEV: 75,
};

export const FILETYPE = { UNKNOWN: 0, CHAR: 2, DIR: 3, FILE: 4, STREAM: 6 };
export const OFLAGS = { CREAT: 1, DIRECTORY: 2, EXCL: 4, TRUNC: 8 };
export const FDFLAGS = { APPEND: 1, NONBLOCK: 4 };
export const EVENT = { CLOCK: 0, FD_READ: 1, FD_WRITE: 2 };
export const RIGHTS_ALL = 0x1fffffffn;

// The calls a thread worker forwards to the kernel, by number (the order is the protocol).
export const CALLS = [
  'fd_advise', 'fd_allocate', 'fd_close', 'fd_datasync', 'fd_fdstat_get', 'fd_fdstat_set_flags',
  'fd_fdstat_set_rights', 'fd_filestat_get', 'fd_filestat_set_size', 'fd_filestat_set_times',
  'fd_pread', 'fd_prestat_get', 'fd_prestat_dir_name', 'fd_pwrite', 'fd_read', 'fd_readdir',
  'fd_renumber', 'fd_seek', 'fd_sync', 'fd_tell', 'fd_write', 'path_create_directory',
  'path_filestat_get', 'path_filestat_set_times', 'path_link', 'path_open', 'path_readlink',
  'path_remove_directory', 'path_rename', 'path_symlink', 'path_unlink_file', 'poll_oneoff',
  'sock_accept', 'sock_recv', 'sock_send', 'sock_shutdown', 'web_connect', 'web_http', 'web_event',
];

// The control block of one thread worker: Int32 0 = state (0 idle, 1 asked, 2 answered),
// Int32 1 = the call or its answer, BigInt64 1.. = the arguments.
export const CTL_BYTES = 128;
export const CTL_ARGS = 12;

// Receives the messages of a port: a worker's own scope, a MessagePort, a Node port.
export function onMessage(port, handle) {
  if (typeof port.on === 'function') port.on('message', handle);
  else port.onmessage = (event) => handle(event.data);
}

// The scope a worker talks to its creator through.
export async function parentPort() {
  if (typeof globalThis.postMessage === 'function' && typeof globalThis.WorkerGlobalScope !== 'undefined') {
    return globalThis;
  }
  const { parentPort: port, workerData } = await import('node:worker_threads');
  return Object.assign(port, { workerData });
}

// Nanoseconds since 1970, with the resolution the platform gives; the same across workers.
export function nowNanos() {
  const ms = performance.timeOrigin + performance.now();
  return BigInt(Math.round(ms * 1e6));
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();
export const utf8 = (text) => encoder.encode(text);
// Decodes bytes of shared memory (TextDecoder refuses shared buffers).
export const text = (bytes) => decoder.decode(bytes.slice());
