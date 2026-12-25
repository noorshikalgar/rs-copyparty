// Upload queue. One file at a time: hash it (worker), handshake, then send the missing chunks 3 at a time.
// Same file again (after a reload or a dropped connection) resumes: the server lists only missing chunks.
import { ApiError } from './api';

const MIB = 1024 * 1024;
/** Same rule as the server (src/upload.rs). */
export const chunkSize = (size: number) => {
  let c = MIB;
  while (Math.ceil(size / c) > 256 && c < 32 * MIB) c *= 2;
  return c;
};

export type UpState = 'queued' | 'hashing' | 'sending' | 'done' | 'failed' | 'cancelled';
export interface Job {
  id: number;
  file: File;
  dir: string;
  /** Final name on the server (may get " (1)"). */
  name: string;
  state: UpState;
  /** Bytes hashed or sent, for the bar. */
  done: number;
  error: string;
  /** Bytes per second while sending. */
  rate: number;
  serverId?: string;
  ctrl?: AbortController;
  /** The folder already had this exact file: nothing was sent. */
  dup?: boolean;
}

export const uploads = $state({ jobs: [] as Job[], open: true });
let seq = 0;
let running = false;
let onDone: (j: Job) => void = () => {};

export function onUploaded(f: (j: Job) => void) {
  onDone = f;
}

export function enqueue(files: File[], dir: string) {
  for (const file of files) uploads.jobs.push({ id: ++seq, file, dir, name: file.name, state: 'queued', done: 0, error: '', rate: 0 });
  uploads.open = true;
  void pump();
}

/** Every file under the dropped folders, with the folder it goes into. Dotfiles are skipped (the server hides them). */
async function walk(entries: FileSystemEntry[], dir: string, out: { file: File; dir: string }[], dirs: string[]) {
  for (const e of entries) {
    if (e.name.startsWith('.')) continue;
    const here = dir ? `${dir}/${e.name}` : e.name;
    if (e.isFile) {
      const f = await new Promise<File | null>((ok) => (e as FileSystemFileEntry).file(ok, () => ok(null)));
      if (f) out.push({ file: f, dir });
    } else if (e.isDirectory) {
      dirs.push(here);
      const r = (e as FileSystemDirectoryEntry).createReader();
      // readEntries hands back batches (about 100) until an empty one.
      for (;;) {
        const batch = await new Promise<FileSystemEntry[]>((ok) => r.readEntries(ok, () => ok([])));
        if (!batch.length) break;
        await walk(batch, here, out, dirs);
      }
    }
  }
}

/**
 * Upload dropped files and folders into `base`. Folders are made first (an existing one is reused: files inside
 * still never overwrite), then their files are queued. Returns what was found, for the toast.
 */
export async function enqueueEntries(entries: FileSystemEntry[], base: string): Promise<{ files: number; folders: number; failed: string[] }> {
  const found: { file: File; dir: string }[] = [];
  const dirs: string[] = [];
  await walk(entries, '', found, dirs);
  const failed: string[] = [];
  const join = (a: string, b: string) => (a && b ? `${a}/${b}` : a || b);
  for (const d of dirs) {
    if (failed.some((f) => d === f || d.startsWith(f + '/'))) continue;
    const at = d.lastIndexOf('/');
    const res = await fetch('/api/mkdir', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ dir: join(base, at < 0 ? '' : d.slice(0, at)), name: d.slice(at + 1) }),
    }).catch(() => null);
    if (!res || (!res.ok && res.status !== 409)) failed.push(d);
  }
  const ok = found.filter((x) => !failed.some((f) => x.dir === f || x.dir.startsWith(f + '/')));
  const byDir = new Map<string, File[]>();
  for (const x of ok) byDir.set(x.dir, [...(byDir.get(x.dir) ?? []), x.file]);
  for (const [d, files] of byDir) enqueue(files, join(base, d));
  return { files: ok.length, folders: dirs.length - failed.length, failed };
}

export const active = () => uploads.jobs.some((j) => j.state === 'queued' || j.state === 'hashing' || j.state === 'sending');

/** Keep a phone's screen on while files are sent: when it goes dark, the browser stops sending. Needs https. */
let lamp: WakeLockSentinel | null = null;
async function awake() {
  if (!running || lamp || document.visibilityState !== 'visible') return;
  try {
    lamp = (await navigator.wakeLock?.request('screen')) ?? null;
    lamp?.addEventListener('release', () => (lamp = null));
    if (!running) void lamp?.release();
  } catch {
    /* battery saver, or not https */
  }
}
document.addEventListener('visibilitychange', () => void awake());

async function pump() {
  if (running) return;
  running = true;
  void awake();
  try {
    for (;;) {
      const j = uploads.jobs.find((x) => x.state === 'queued');
      if (!j) break;
      await run(j);
    }
  } finally {
    running = false;
    void lamp?.release();
  }
}

function hash(j: Job, chunk: number): Promise<string[]> {
  return new Promise((ok, fail) => {
    const w = new Worker(new URL('./hash.worker.ts', import.meta.url), { type: 'module' });
    const stop = () => { w.terminate(); fail(new DOMException('cancelled', 'AbortError')); };
    j.ctrl!.signal.addEventListener('abort', stop);
    w.onmessage = (e) => {
      const d = e.data;
      if (d.progress != null) j.done = d.progress;
      else {
        w.terminate();
        j.ctrl!.signal.removeEventListener('abort', stop);
        d.hashes ? ok(d.hashes) : fail(new Error(d.error));
      }
    };
    w.postMessage({ file: j.file, chunk });
  });
}

async function call<T>(url: string, init: RequestInit): Promise<T> {
  let res: Response;
  try {
    res = await fetch(url, init);
  } catch (e) {
    if ((e as Error).name === 'AbortError') throw e;
    throw new ApiError(0, 'offline', 'Can’t reach the server.');
  }
  if (!res.ok) {
    const b = await res.json().catch(() => ({}));
    throw new ApiError(res.status, b.code ?? 'http', b.error ?? `The server answered ${res.status}.`);
  }
  return res.status === 204 ? (undefined as T) : res.json();
}

async function run(j: Job) {
  j.ctrl = new AbortController();
  const signal = j.ctrl.signal;
  const chunk = chunkSize(j.file.size);
  try {
    j.state = 'hashing';
    j.done = 0;
    const hashes = await hash(j, chunk);
    const shake = () =>
      call<{ id: string; name: string; chunk: number; need: number[]; dup?: boolean }>('/api/up', {
        method: 'POST',
        signal,
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ dir: j.dir, name: j.file.name, size: j.file.size, lmod: j.file.lastModified, hashes }),
      });
    let h = await shake();
    j.serverId = h.id;
    j.name = h.name;
    if (h.dup) {
      j.dup = true;
      j.state = 'done';
      j.done = j.file.size;
      onDone(j);
      return;
    }
    j.state = 'sending';
    const total = hashes.length;
    j.done = (total - h.need.length) * chunk;
    const t0 = performance.now();
    let sent = 0;
    let finished = h.need.length === 0;

    const send = async (i: number) => {
      for (let attempt = 0; ; attempt++) {
        try {
          const r = await call<{ done: boolean; name: string }>(`/api/up/${h.id}/${i}`, {
            method: 'PUT',
            signal,
            body: j.file.slice(i * chunk, (i + 1) * chunk),
          });
          const n = Math.min(chunk, j.file.size - i * chunk);
          j.done += n;
          sent += n;
          j.rate = sent / Math.max(0.001, (performance.now() - t0) / 1000);
          if (r.done) { finished = true; j.name = r.name; }
          return;
        } catch (e) {
          const a = e as ApiError;
          if ((e as Error).name === 'AbortError') throw e;
          // Damaged on the way: a few tries. Server away (restart, proxy 502/503, Wi-Fi gone): keep trying for
          // about two minutes; the server keeps unfinished uploads across a restart, so this carries on.
          const away = a.offline || a.status === 502 || a.status === 503 || a.status === 504;
          const retry = away || a.code === 'hash_mismatch' || a.status >= 500;
          if (!retry || attempt >= (away ? 16 : 4)) throw e;
          await new Promise((f) => setTimeout(f, Math.min(10_000, 500 * 2 ** attempt)));
        }
      }
    };
    const todo = [...h.need];
    await Promise.all(
      Array.from({ length: Math.min(3, todo.length) }, async () => {
        for (let i = todo.shift(); i != null; i = todo.shift()) await send(i);
      }),
    );
    if (!finished) {
      // Every chunk acknowledged but no "done": ask once more, the server finishes what it has.
      h = await shake();
      if (h.need.length) throw new ApiError(500, 'incomplete', 'Some chunks didn’t arrive. Retry to send them.');
    }
    j.state = 'done';
    j.done = j.file.size;
    onDone(j);
  } catch (e) {
    if ((e as Error).name === 'AbortError') {
      j.state = 'cancelled';
      if (j.serverId) void fetch(`/api/up/${j.serverId}`, { method: 'DELETE' }).catch(() => {});
    } else {
      j.state = 'failed';
      j.error = (e as Error).message;
    }
  }
}

export function cancel(j: Job) {
  if (j.state === 'queued') j.state = 'cancelled';
  else j.ctrl?.abort();
}

export function retry(j: Job) {
  j.state = 'queued';
  j.error = '';
  void pump();
}

export function clearFinished() {
  uploads.jobs = uploads.jobs.filter((j) => j.state !== 'done' && j.state !== 'cancelled' && j.state !== 'failed');
}
