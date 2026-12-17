// The own folder (Chromium's File System Access): a mirror of a server's files in a folder the
// user picked. The origin private file system stays the live store (only it has synchronous
// access handles); the folder is brought in step at save points. `.hybrid-sync.json` in the
// folder records what the last sync wrote (path → size and the folder file's time), so a
// change made in the folder meanwhile (the world played elsewhere) is seen. Nothing is deleted
// silently: a file the mirror never wrote is never removed, and a conflict keeps both sides.
//
// The mirror maps the folder `base` of the server (`''` = the whole server, or the world's
// folder for a folder that holds a world) to the picked folder's top.

import { handleSource, removeHandleFile, walk, writeHandleFile } from './store.js';

export const MANIFEST = '.hybrid-sync.json';
const CONFLICT = /^world-conflict-/;

// Files of the picked folder that are not part of the mirror.
const outside = (path) => path === MANIFEST || CONFLICT.test(path.split('/')[0]);

export async function readManifest(folder) {
  try {
    const file = await (await folder.getFileHandle(MANIFEST)).getFile();
    return JSON.parse(await file.text());
  } catch {
    return null;
  }
}

async function writeManifest(folder, manifest) {
  const writable = await (await folder.getFileHandle(MANIFEST, { create: true })).createWritable();
  await writable.write(JSON.stringify(manifest));
  await writable.close();
}

// Whether the folder holds anything (besides our manifest).
export async function isEmpty(folder) {
  for await (const name of folder.keys()) if (name !== MANIFEST) return false;
  return true;
}

// Whether the folder's files differ from what the last sync wrote (changed, added, removed).
export async function folderChanged(folder, manifest) {
  if (!manifest) return true;
  const now = await walk(handleSource(folder), '', outside);
  const known = manifest.files ?? {};
  if (now.length !== Object.keys(known).length) return true;
  return now.some((f) => !known[f.path] || known[f.path].size !== f.size || known[f.path].folderMtime !== f.mtimeMs);
}

// Copies the server's files under `base` of `source` that changed since the last sync into
// `folder`, removes the files an earlier sync wrote that the server removed since, and writes
// the manifest. Returns { copied, removed, generation }.
export async function push(source, base, folder) {
  const manifest = (await readManifest(folder)) ?? { version: 1, generation: 0, files: {} };
  const known = manifest.files ?? {};
  const current = await walk(handleSource(folder), '', outside);
  const inFolder = new Map(current.map((f) => [f.path, f]));
  const files = {};
  let copied = 0;
  let removed = 0;
  for (const file of await walk(source, base)) {
    const before = known[file.path];
    const there = inFolder.get(file.path);
    const same = before && there && before.size === file.size && before.mtimeMs === file.mtimeMs
      && there.size === before.size && there.mtimeMs === before.folderMtime;
    if (same) {
      files[file.path] = before;
      continue;
    }
    const full = base ? `${base}/${file.path}` : file.path;
    const folderMtime = await writeHandleFile(folder, file.path, await source.stream(full));
    files[file.path] = { size: file.size, mtimeMs: file.mtimeMs, folderMtime };
    copied++;
  }
  for (const path of Object.keys(known)) {
    if (files[path]) continue;
    const there = inFolder.get(path);
    // Only a file still as the last sync left it: an edited one stays.
    if (there && there.size === known[path].size && there.mtimeMs === known[path].folderMtime) {
      await removeHandleFile(folder, path);
      removed++;
    }
  }
  const generation = (manifest.generation ?? 0) + 1;
  await writeManifest(folder, { version: 1, generation, base, files });
  return { copied, removed, generation };
}

// Records the folder as in step with the server's files under `base` of `source` (after the
// folder's files were copied into the server).
export async function adopt(source, base, folder) {
  const server = new Map((await walk(source, base)).map((f) => [f.path, f]));
  const files = {};
  for (const file of await walk(handleSource(folder), '', outside)) {
    const copy = server.get(file.path);
    files[file.path] = { size: file.size, mtimeMs: copy && copy.size === file.size ? copy.mtimeMs : -1, folderMtime: file.mtimeMs };
  }
  const manifest = await readManifest(folder);
  await writeManifest(folder, { version: 1, generation: (manifest?.generation ?? 0) + 1, base, files });
}

// Copies the folder's mirrored files (not the conflict copies) into `world-conflict-<time>/`
// in the same folder, before the server's side replaces them.
export async function keepConflict(folder) {
  const name = `world-conflict-${new Date().toISOString().replaceAll(':', '-').slice(0, 19)}`;
  const source = handleSource(folder);
  for (const file of await walk(source, '', outside)) {
    await writeHandleFile(folder, `${name}/${file.path}`, await source.stream(file.path));
  }
  return name;
}

// The files of the folder to copy into the server ([{ path, size, stream() }]).
export async function folderFiles(folder) {
  const source = handleSource(folder);
  return (await walk(source, '', outside)).map((f) => ({ ...f, stream: () => source.stream(f.path) }));
}
