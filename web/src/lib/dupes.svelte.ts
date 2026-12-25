// Looking for files with the same content, and moving the extra ones to the trash.
import * as api from './api';
import { app } from './state.svelte';

export interface Copy { path: string; modified: number | null; can_delete: boolean }
export interface Group { size: number; files: Copy[] }
export interface Found { groups: Group[]; count: number; extra: number; looked: number }
type Reply = { found: Found } | { job: string; done: number; total: number };

export const dupes = $state({ open: false, dir: '' });
export const canFindDupes = () => !api.shareId && !!app.info?.features.includes('duplicates') && !!app.info.volumes.some((v) => v.perms.read);
export const findDupes = (dir = '') => Object.assign(dupes, { open: true, dir });

/** The search before this one, until the server has let go of it: it does one at a time. */
let before: Promise<unknown> = Promise.resolve();
export function look(dir: string, step: (part: number | null) => void, signal: AbortSignal): Promise<Found> {
  const r = before.then(() => {
    if (signal.aborted) throw new DOMException('Stopped', 'AbortError');
    return ask(dir, step, signal);
  });
  before = r.catch(() => {});
  return r;
}

/** Ask the server to look; `step` hears how far it is, or null while another search has its turn. Aborting stops the search on the server too. */
async function ask(dir: string, step: (part: number | null) => void, signal: AbortSignal): Promise<Found> {
  let r = await api.post<Reply>('/api/duplicates', { dir });
  let job = '';
  /** Tell the server, and wait until it has really stopped. */
  const stop = async () => {
    await api.json(`/api/move/${job}`, undefined, { method: 'DELETE' }).catch(() => {});
    for (let i = 0; i < 20; i++) {
      const s = await api.json<Reply>(`/api/move/${job}`).catch(() => null);
      if (!s || !('job' in s)) return;
      await new Promise((ok) => setTimeout(ok, 100));
    }
  };
  while ('job' in r) {
    job = r.job;
    if (signal.aborted) { await stop(); break; }
    step(r.total ? r.done / r.total : null);
    await new Promise((ok) => setTimeout(ok, 700));
    if (signal.aborted) { await stop(); break; }
    r = await api.json<Reply>(`/api/move/${job}`).catch((e: api.ApiError) => {
      if (e.offline) return r; // the server carries on
      throw e;
    });
  }
  if (!('found' in r)) throw new DOMException('Stopped', 'AbortError');
  return r.found;
}

/** All but the oldest that may go. A copy that can't be deleted stays anyway, so then every other one is extra. */
export function extras(g: Group): string[] {
  const keep = g.files.find((f) => !f.can_delete) ?? g.files[0];
  return g.files.filter((f) => f !== keep && f.can_delete).map((f) => f.path);
}
export async function toTrash(paths: string[]) {
  for (let i = 0; i < paths.length; i += 200) await api.post('/api/delete', { paths: paths.slice(i, i + 200) });
}
