// Photo backup from a phone: pick everything, only what the server doesn't have is sent.
// A web page can't look into the phone's photos or work in the background, so the person starts it.
import * as api from './api';
import { app } from './state.svelte';
import { enqueue, uploads } from './upload.svelte';

const KEY = 'rcp.backup';
interface Saved { dir: string; at: number; count: number }
export const backup = $state({ open: false });
export const canBackup = () => !api.shareId && !!app.info?.features.includes('have') && app.info.volumes.some((v) => v.perms.read && v.perms.write);
/** Phones and tablets: that is where photos are. */
export const handheld = matchMedia('(pointer: coarse)').matches;

/** One per person: two people may use one phone. */
const key = () => `${KEY}:${app.user ?? ''}`;
export function lastBackup(): Saved | null {
  try {
    return JSON.parse(localStorage.getItem(key()) ?? 'null');
  } catch {
    return null;
  }
}
/** Folders are only as good as their volume: it may be gone, or not writable any more. */
export function goodFor(dir: string): boolean {
  const v = volumeOf(dir);
  return !!v && v.perms.read && v.perms.write;
}
export function volumeOf(dir: string) {
  return (app.info?.volumes ?? []).filter((v) => !v.url || dir === v.url || dir.startsWith(v.url + '/')).sort((a, b) => b.url.length - a.url.length)[0];
}

function edges(files: File[], step: (n: number) => void): Promise<(string | null)[]> {
  return new Promise((ok, fail) => {
    const w = new Worker(new URL('./edges.worker.ts', import.meta.url), { type: 'module' });
    w.onmessage = (e) => {
      if (e.data.done) return step(e.data.done);
      w.terminate();
      ok(e.data.edges);
    };
    w.onerror = () => { w.terminate(); fail(new Error('The photos couldn’t be read.')); };
    w.postMessage(files);
  });
}

/** Ask what is new and queue it. Returns how many were sent off and how many were there already. */
export async function run(files: File[], dir: string, step: (n: number) => void): Promise<{ fresh: number; there: number }> {
  const hashes = await edges(files, step);
  const there = new Set<number>();
  const PART = 2000;
  for (let i = 0; i < files.length; i += PART) {
    const part = files.slice(i, i + PART).map((f, k) => ({ size: f.size, edges: hashes[i + k] ?? '' }));
    const r = await api.post<{ have: number[] }>('/api/have', { dir, files: part });
    for (const k of r.have) there.add(i + k);
  }
  const fresh = files.filter((_, i) => !there.has(i));
  if (fresh.length) {
    enqueue(fresh, dir);
    uploads.open = fresh.length < 4; // the count says enough; the list would hide the folder
  }
  try {
    localStorage.setItem(key(), JSON.stringify({ dir, at: Date.now(), count: fresh.length }));
  } catch {
    /* it asks for the folder again next time */
  }
  return { fresh: fresh.length, there: there.size };
}
