// What belongs to the server, not to this browser: the key for a dashboard and the nearly-full warning.
import * as api from './api';
import { app, loadInfo } from './state.svelte';

const GB = 1e9;
export const LIMITS = [5, 10, 20, 50, 100, 200, 500, 1000].map((n) => n * GB);

export const canDash = () => !api.shareId && !!app.user && !!app.info?.features.includes('stats');
export interface DashKey { created: number | null; key?: string }
const KEY = '/api/stats/key';
export const dashKey = () => api.json<DashKey>(KEY);
export const makeDashKey = () => api.post<DashKey>(KEY, null);
export const dropDashKey = () => api.json<void>(KEY, undefined, { method: 'DELETE' });

export async function setDiskWarn(bytes: number | null) {
  await api.post('/api/settings', { disk_warn: bytes });
  await loadInfo();
}

// ----- the notice: for people who can do something about it, and gone for a day once closed -----
const HUSH = 'rcp.disk-hush';
function hushed(): number {
  try {
    return +(localStorage.getItem(HUSH) ?? 0);
  } catch {
    return 0;
  }
}
let until = $state(hushed());
export function hush() {
  until = Date.now() + 864e5;
  try {
    localStorage.setItem(HUSH, String(until));
  } catch {
    /* it comes back on the next visit */
  }
}

/** The volumes on the fullest disk, if it is nearly full. */
export function lowDisk(): { free: number; names: string[] } | null {
  if (api.shareId || until > Date.now()) return null;
  const low = (app.info?.volumes ?? []).filter((v) => v.low && v.free != null && (v.perms.write || v.perms.delete));
  if (!low.length) return null;
  const free = Math.min(...low.map((v) => v.free!));
  // Volumes on one disk report the same free space, give or take what was just written.
  return { free, names: low.filter((v) => v.free! - free <= free / 1000).map((v) => v.name) };
}
