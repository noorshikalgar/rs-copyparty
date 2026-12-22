// Reads what is inside a zip without downloading it: the list of files stands at the end of a zip, so a few range
// requests are enough, however big it is. One file can be taken out the same way. Nothing is written anywhere.

export interface ZipEntry {
  /** "Photos/a.jpg", never starting with "/" and without ".." */
  path: string;
  dir: boolean;
  size: number;
  packed: number;
  modified: number | null;
  method: number;
  locked: boolean;
  offset: number;
}
export class ZipError extends Error {}

const MAX_LIST = 64 * 1024 * 1024;
/** The biggest single file opened inside the browser. */
export const MAX_OPEN = 200 * 1024 * 1024;

async function range(url: string, from: number, to: number, signal?: AbortSignal): Promise<Uint8Array> {
  const r = await fetch(url, { headers: { range: `bytes=${from}-${to - 1}` }, signal });
  if (r.status !== 206) {
    void r.body?.cancel();
    throw new Error(`The server answered ${r.status}.`);
  }
  return new Uint8Array(await r.arrayBuffer());
}

const view = (b: Uint8Array) => new DataView(b.buffer, b.byteOffset, b.byteLength);
const big = (v: DataView, o: number) => Number(v.getBigUint64(o, true));

function nameOf(b: Uint8Array): string {
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(b);
  } catch {
    return new TextDecoder('windows-1252').decode(b);
  }
}

function when(date: number, time: number): number | null {
  // Tools that keep no time write the first day a zip can hold.
  if (!date || (date === 33 && !time)) return null;
  const d = new Date(1980 + (date >> 9), ((date >> 5) & 15) - 1, date & 31, time >> 11, (time >> 5) & 63, (time & 31) * 2);
  return Number.isNaN(d.getTime()) ? null : d.getTime();
}

export async function listZip(url: string, size: number, signal?: AbortSignal): Promise<ZipEntry[]> {
  const bad = () => new ZipError('This zip is damaged or not complete.');
  if (size < 22) throw bad();
  // The end record is 22 bytes plus a comment of up to 64 KB.
  const from = Math.max(0, size - 65_557);
  const tail = await range(url, from, size, signal);
  const t = view(tail);
  let e = tail.length - 22;
  while (e >= 0 && t.getUint32(e, true) !== 0x06054b50) e--;
  if (e < 0) throw bad();
  let count = t.getUint16(e + 10, true);
  let len = t.getUint32(e + 12, true);
  let start = t.getUint32(e + 16, true);
  // Zip64: over 4 GB or 65,535 files.
  if (e >= 20 && t.getUint32(e - 20, true) === 0x07064b50) {
    const at = big(t, e - 20 + 8);
    const rec = at >= from ? tail.subarray(at - from) : await range(url, at, Math.min(size, at + 56), signal);
    const r = view(rec);
    if (rec.length < 56 || r.getUint32(0, true) !== 0x06064b50) throw bad();
    count = big(r, 32);
    len = big(r, 40);
    start = big(r, 48);
  }
  if (start + len > size) throw bad();
  if (len > MAX_LIST) throw new ZipError('This zip holds too many files to list here.');
  if (!len) return [];
  const b = start >= from ? tail.subarray(start - from, start - from + len) : await range(url, start, start + len, signal);
  const v = view(b);
  const out: ZipEntry[] = [];
  let p = 0;
  while (out.length < count && p + 46 <= b.length && v.getUint32(p, true) === 0x02014b50) {
    const n = v.getUint16(p + 28, true);
    const x = v.getUint16(p + 30, true);
    let packed = v.getUint32(p + 20, true);
    let full = v.getUint32(p + 24, true);
    let offset = v.getUint32(p + 42, true);
    // Zip64 sizes stand in an extra field, only the ones that didn't fit.
    for (let q = p + 46 + n; q + 4 <= p + 46 + n + x; ) {
      const l = v.getUint16(q + 2, true);
      if (v.getUint16(q, true) === 1) {
        let o = q + 4;
        const next = () => ((o += 8), big(v, o - 8));
        if (full === 0xffffffff) full = next();
        if (packed === 0xffffffff) packed = next();
        if (offset === 0xffffffff) offset = next();
      }
      q += 4 + l;
    }
    const raw = nameOf(b.subarray(p + 46, p + 46 + n)).replaceAll('\\', '/');
    const path = raw.split('/').filter((s) => s && s !== '.' && s !== '..').join('/');
    if (path)
      out.push({
        path, dir: raw.endsWith('/'), size: full, packed, offset,
        modified: when(v.getUint16(p + 14, true), v.getUint16(p + 12, true)),
        method: v.getUint16(p + 10, true),
        locked: (v.getUint16(p + 8, true) & 1) === 1,
      });
    p += 46 + n + x + v.getUint16(p + 32, true);
  }
  if (out.length === 0 && count > 0) throw bad();
  return out;
}

/** One file's bytes. */
export async function openEntry(url: string, e: ZipEntry, signal?: AbortSignal): Promise<Blob> {
  if (e.locked) throw new ZipError('This file is locked with a password.');
  if (e.size > MAX_OPEN) throw new ZipError('This file is too big to open here. Download the whole zip instead.');
  if (e.method !== 0 && e.method !== 8) throw new ZipError('This file is packed in a way the browser can’t open. Download the zip instead.');
  if (!e.size) return new Blob([]);
  const h = view(await range(url, e.offset, e.offset + 30, signal));
  if (h.getUint32(0, true) !== 0x04034b50) throw new ZipError('This zip is damaged or not complete.');
  const at = e.offset + 30 + h.getUint16(26, true) + h.getUint16(28, true);
  const data = await range(url, at, at + e.packed, signal);
  if (e.method === 0) return new Blob([data as BlobPart]);
  // Stop as soon as more comes out than the list promised: a "zip bomb" must not fill the memory.
  const parts: BlobPart[] = [];
  let got = 0;
  const r = new Blob([data as BlobPart]).stream().pipeThrough(new DecompressionStream('deflate-raw')).getReader();
  try {
    for (;;) {
      const { done, value } = await r.read();
      if (done) break;
      got += value.length;
      if (got > e.size) throw new ZipError('This zip is damaged or not complete.');
      parts.push(value as BlobPart);
    }
  } catch (err) {
    void r.cancel().catch(() => {});
    throw err instanceof ZipError ? err : new ZipError('This file inside the zip is damaged.');
  }
  return new Blob(parts);
}

export interface Row {
  name: string;
  path: string;
  /** The file; none for a folder. */
  entry: ZipEntry | null;
  size: number;
  modified: number | null;
}
/** What stands directly in folder `dir`, folders first. Many zips never name their folders, so they are worked out. */
export function rowsIn(all: ZipEntry[], dir: string): Row[] {
  const pre = dir ? dir + '/' : '';
  const dirs = new Map<string, Row>();
  const files: Row[] = [];
  for (const e of all) {
    if (!e.path.startsWith(pre)) continue;
    const rest = e.path.slice(pre.length);
    if (!rest) continue;
    const cut = rest.indexOf('/');
    if (cut < 0 && !e.dir) files.push({ name: rest, path: e.path, entry: e, size: e.size, modified: e.modified });
    else {
      const name = cut < 0 ? rest : rest.slice(0, cut);
      const d = dirs.get(name) ?? { name, path: pre + name, entry: null, size: 0, modified: null };
      d.size += e.size;
      dirs.set(name, d);
    }
  }
  const by = (a: Row, b: Row) => a.name.localeCompare(b.name, undefined, { numeric: true });
  return [...[...dirs.values()].sort(by), ...files.sort(by)];
}
