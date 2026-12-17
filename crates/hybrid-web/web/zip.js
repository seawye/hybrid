// ZIP archives. `unzip` reads a small archive held in memory (the kernel's folder archives).
// `ZipWriter` and `ZipReader` stream: the server's exports and imports, which may be larger
// than memory and than 4 GiB (ZIP64), read and write one file at a time.

const TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return table;
})();

// Continues the CRC-32 `crc` (start with 0) over `data`.
export function crc32(data, crc = 0) {
  crc = ~crc >>> 0;
  for (let i = 0; i < data.length; i++) crc = TABLE[(crc ^ data[i]) & 0xff] ^ (crc >>> 8);
  return ~crc >>> 0;
}

// The files of a ZIP ([name, bytes]); folders are left out.
export async function unzip(buffer) {
  const bytes = new Uint8Array(buffer);
  const view = new DataView(buffer);
  let end = bytes.length - 22;
  while (end >= 0 && view.getUint32(end, true) !== 0x06054b50) end--;
  if (end < 0) throw new Error('not a ZIP archive');
  const count = view.getUint16(end + 10, true);
  let at = view.getUint32(end + 16, true);
  const decoder = new TextDecoder();
  const files = [];
  for (let i = 0; i < count; i++) {
    if (view.getUint32(at, true) !== 0x02014b50) throw new Error('damaged ZIP archive');
    const method = view.getUint16(at + 10, true);
    const compressed = view.getUint32(at + 20, true);
    const nameLength = view.getUint16(at + 28, true);
    const extra = view.getUint16(at + 30, true);
    const comment = view.getUint16(at + 32, true);
    const local = view.getUint32(at + 42, true);
    const name = decoder.decode(bytes.subarray(at + 46, at + 46 + nameLength));
    at += 46 + nameLength + extra + comment;
    if (name.endsWith('/')) continue;
    const start = local + 30 + view.getUint16(local + 26, true) + view.getUint16(local + 28, true);
    const raw = bytes.subarray(start, start + compressed);
    if (method === 0) files.push([name, raw.slice()]);
    else if (method === 8) {
      const stream = new Blob([raw]).stream().pipeThrough(new DecompressionStream('deflate-raw'));
      files.push([name, new Uint8Array(await new Response(stream).arrayBuffer())]);
    } else throw new Error(`${name}: compression method ${method} is not supported`);
  }
  return files;
}

const MAX32 = 0xffffffff;
// Entries this large (uncompressed) get ZIP64 sizes in their local header and data descriptor:
// deflate may grow data a little, so the limit leaves room below 4 GiB.
const ZIP64_ENTRY = 0xf0000000;

const encoder = new TextEncoder();

function record(size, fill) {
  const bytes = new Uint8Array(size);
  fill(new DataView(bytes.buffer));
  return bytes;
}

function dosTime(ms) {
  const d = new Date(ms);
  const time = (d.getHours() << 11) | (d.getMinutes() << 5) | (d.getSeconds() >> 1);
  const date = (Math.max(0, d.getFullYear() - 1980) << 9) | ((d.getMonth() + 1) << 5) | d.getDate();
  return { time, date };
}

// Writes a ZIP archive into `sink` (a WritableStream) one entry at a time, with data
// descriptors (sizes and CRC after the data, so nothing is read twice) and ZIP64 where sizes,
// offsets or the count need it.
export class ZipWriter {
  constructor(sink) {
    this.writer = sink.getWriter();
    this.offset = 0;
    this.entries = [];
  }

  async write(bytes) {
    await this.writer.write(bytes);
    this.offset += bytes.length;
  }

  // Adds the file `name` with `size` bytes from `stream` (a ReadableStream of Uint8Array),
  // deflated unless `store` (data that is already compressed, such as region files).
  async add(name, { size, stream, mtimeMs = Date.now(), store = false }) {
    const nameBytes = encoder.encode(name);
    const big = size >= ZIP64_ENTRY;
    const method = store ? 0 : 8;
    const { time, date } = dosTime(mtimeMs);
    const offset = this.offset;
    const extra = big ? record(20, (v) => {
      v.setUint16(0, 0x0001, true);
      v.setUint16(2, 16, true);
    }) : new Uint8Array(0);
    await this.write(record(30, (v) => {
      v.setUint32(0, 0x04034b50, true);
      v.setUint16(4, 45, true);
      v.setUint16(6, 0x0808, true);
      v.setUint16(8, method, true);
      v.setUint16(10, time, true);
      v.setUint16(12, date, true);
      v.setUint32(18, big ? MAX32 : 0, true);
      v.setUint32(22, big ? MAX32 : 0, true);
      v.setUint16(26, nameBytes.length, true);
      v.setUint16(28, extra.length, true);
    }));
    await this.write(nameBytes);
    if (extra.length) await this.write(extra);
    let crc = 0;
    let raw = 0;
    const counted = stream.pipeThrough(new TransformStream({
      transform(chunk, out) {
        crc = crc32(chunk, crc);
        raw += chunk.length;
        out.enqueue(chunk);
      },
    }));
    const data = store ? counted : counted.pipeThrough(new CompressionStream('deflate-raw'));
    const start = this.offset;
    const reader = data.getReader();
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      await this.write(value);
    }
    const compressed = this.offset - start;
    if (!big && (raw > MAX32 || compressed > MAX32)) throw new Error(`${name}: grew beyond 4 GiB while it was read`);
    await this.write(record(big ? 24 : 16, (v) => {
      v.setUint32(0, 0x08074b50, true);
      v.setUint32(4, crc, true);
      if (big) {
        v.setBigUint64(8, BigInt(compressed), true);
        v.setBigUint64(16, BigInt(raw), true);
      } else {
        v.setUint32(8, compressed, true);
        v.setUint32(12, raw, true);
      }
    }));
    this.entries.push({ nameBytes, method, time, date, crc, compressed, raw, offset });
  }

  // Writes the central directory and closes the sink.
  async close() {
    const start = this.offset;
    for (const e of this.entries) {
      const wide = [e.raw >= MAX32, e.compressed >= MAX32, e.offset >= MAX32];
      const fields = wide.filter(Boolean).length;
      const extra = fields ? record(4 + 8 * fields, (v) => {
        v.setUint16(0, 0x0001, true);
        v.setUint16(2, 8 * fields, true);
        let at = 4;
        for (const [i, value] of [e.raw, e.compressed, e.offset].entries()) {
          if (wide[i]) {
            v.setBigUint64(at, BigInt(value), true);
            at += 8;
          }
        }
      }) : new Uint8Array(0);
      await this.write(record(46, (v) => {
        v.setUint32(0, 0x02014b50, true);
        v.setUint16(4, (3 << 8) | 45, true);
        v.setUint16(6, 45, true);
        v.setUint16(8, 0x0808, true);
        v.setUint16(10, e.method, true);
        v.setUint16(12, e.time, true);
        v.setUint16(14, e.date, true);
        v.setUint32(16, e.crc, true);
        v.setUint32(20, wide[1] ? MAX32 : e.compressed, true);
        v.setUint32(24, wide[0] ? MAX32 : e.raw, true);
        v.setUint16(28, e.nameBytes.length, true);
        v.setUint16(30, extra.length, true);
        v.setUint32(38, (0o100644 << 16) >>> 0, true);
        v.setUint32(42, wide[2] ? MAX32 : e.offset, true);
      }));
      await this.write(e.nameBytes);
      if (extra.length) await this.write(extra);
    }
    const size = this.offset - start;
    const count = this.entries.length;
    if (count >= 0xffff || start >= MAX32 || size >= MAX32) {
      const at = this.offset;
      await this.write(record(56, (v) => {
        v.setUint32(0, 0x06064b50, true);
        v.setBigUint64(4, 44n, true);
        v.setUint16(12, 45, true);
        v.setUint16(14, 45, true);
        v.setBigUint64(24, BigInt(count), true);
        v.setBigUint64(32, BigInt(count), true);
        v.setBigUint64(40, BigInt(size), true);
        v.setBigUint64(48, BigInt(start), true);
      }));
      await this.write(record(20, (v) => {
        v.setUint32(0, 0x07064b50, true);
        v.setBigUint64(8, BigInt(at), true);
        v.setUint32(16, 1, true);
      }));
    }
    await this.write(record(22, (v) => {
      v.setUint32(0, 0x06054b50, true);
      v.setUint16(8, Math.min(count, 0xffff), true);
      v.setUint16(10, Math.min(count, 0xffff), true);
      v.setUint32(12, Math.min(size, MAX32), true);
      v.setUint32(16, Math.min(start, MAX32), true);
    }));
    await this.writer.close();
  }
}

// The normalised relative path of the archive entry `name`, or null for a folder entry. Throws
// for names that leave the archive's folder: `..`, absolute paths, drive letters, NUL.
export function safePath(name) {
  const path = name.replaceAll('\\', '/');
  if (path.startsWith('/') || /^[a-zA-Z]:/.test(path) || /[\0-\x1f]/.test(path)) {
    throw new Error(`the archive names a file outside its folder: ${JSON.stringify(name)}`);
  }
  const parts = [];
  for (const part of path.split('/')) {
    if (part === '' || part === '.') continue;
    if (part === '..') throw new Error(`the archive names a file outside its folder: ${JSON.stringify(name)}`);
    parts.push(part);
  }
  if (path.endsWith('/') || parts.length === 0) return null;
  return parts.join('/');
}

// Reads a ZIP archive in a Blob (a File the user picked) without reading it whole: the central
// directory first, then each entry's data as a stream when asked for.
export class ZipReader {
  constructor(blob) {
    this.blob = blob;
  }

  async bytes(at, length) {
    return new Uint8Array(await this.blob.slice(at, at + length).arrayBuffer());
  }

  // The entries: [{ name (raw), path (safePath, null for folders), method, compressed, size,
  // crc, local }]. Throws for symlinks, encrypted entries and names outside the folder.
  async entries() {
    const size = this.blob.size;
    const tailLength = Math.min(size, 65557);
    const tail = await this.bytes(size - tailLength, tailLength);
    const tv = new DataView(tail.buffer);
    let end = tail.length - 22;
    while (end >= 0 && tv.getUint32(end, true) !== 0x06054b50) end--;
    if (end < 0) throw new Error('not a ZIP archive');
    let count = tv.getUint16(end + 10, true);
    let cdSize = tv.getUint32(end + 12, true);
    let cdStart = tv.getUint32(end + 16, true);
    if (end >= 20 && tv.getUint32(end - 20, true) === 0x07064b50) {
      const at = Number(tv.getBigUint64(end - 12, true));
      const z = new DataView((await this.bytes(at, 56)).buffer);
      if (z.getUint32(0, true) !== 0x06064b50) throw new Error('damaged ZIP64 archive');
      count = Number(z.getBigUint64(32, true));
      cdSize = Number(z.getBigUint64(40, true));
      cdStart = Number(z.getBigUint64(48, true));
    }
    if (cdStart + cdSize > size) throw new Error('damaged ZIP archive');
    const cd = await this.bytes(cdStart, cdSize);
    const v = new DataView(cd.buffer);
    const decoder = new TextDecoder();
    const list = [];
    let at = 0;
    for (let i = 0; i < count; i++) {
      if (at + 46 > cd.length || v.getUint32(at, true) !== 0x02014b50) throw new Error('damaged ZIP archive');
      const made = v.getUint16(at + 4, true) >> 8;
      const flags = v.getUint16(at + 8, true);
      const method = v.getUint16(at + 10, true);
      const crc = v.getUint32(at + 16, true);
      let compressed = v.getUint32(at + 20, true);
      let raw = v.getUint32(at + 24, true);
      const nameLength = v.getUint16(at + 28, true);
      const extraLength = v.getUint16(at + 30, true);
      const commentLength = v.getUint16(at + 32, true);
      const external = v.getUint32(at + 38, true);
      let local = v.getUint32(at + 42, true);
      const name = decoder.decode(cd.subarray(at + 46, at + 46 + nameLength));
      let e = at + 46 + nameLength;
      const extraEnd = e + extraLength;
      while (e + 4 <= extraEnd) {
        const id = v.getUint16(e, true);
        const length = v.getUint16(e + 2, true);
        if (id === 0x0001) {
          let f = e + 4;
          const next = () => {
            const value = Number(v.getBigUint64(f, true));
            f += 8;
            return value;
          };
          if (raw === MAX32) raw = next();
          if (compressed === MAX32) compressed = next();
          if (local === MAX32) local = next();
        }
        e += 4 + length;
      }
      at = extraEnd + commentLength;
      if (made === 3 && ((external >>> 16) & 0o170000) === 0o120000) {
        throw new Error(`the archive holds a symbolic link: ${JSON.stringify(name)}`);
      }
      if (flags & 1) throw new Error(`the archive is encrypted: ${JSON.stringify(name)}`);
      const path = safePath(name);
      if (path !== null && method !== 0 && method !== 8) {
        throw new Error(`${name}: compression method ${method} is not supported`);
      }
      list.push({ name, path, method, compressed, size: raw, crc, local });
    }
    return list;
  }

  // The data of `entry` as a stream. It fails when the data inflates beyond the entry's
  // declared size (a ZIP bomb) or its CRC does not match.
  async stream(entry) {
    const head = new DataView((await this.bytes(entry.local, 30)).buffer);
    if (head.getUint32(0, true) !== 0x04034b50) throw new Error(`${entry.name}: damaged ZIP entry`);
    const start = entry.local + 30 + head.getUint16(26, true) + head.getUint16(28, true);
    if (start + entry.compressed > this.blob.size) throw new Error(`${entry.name}: damaged ZIP entry`);
    let data = this.blob.slice(start, start + entry.compressed).stream();
    if (entry.method === 8) data = data.pipeThrough(new DecompressionStream('deflate-raw'));
    let total = 0;
    let crc = 0;
    return data.pipeThrough(new TransformStream({
      transform(chunk, out) {
        total += chunk.length;
        if (total > entry.size) throw new Error(`${entry.name}: inflates beyond its declared size`);
        crc = crc32(chunk, crc);
        out.enqueue(chunk);
      },
      flush() {
        if (total !== entry.size) throw new Error(`${entry.name}: shorter than its declared size`);
        if (crc !== entry.crc) throw new Error(`${entry.name}: damaged (CRC)`);
      },
    }));
  }
}
