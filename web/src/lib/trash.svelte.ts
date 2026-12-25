// The trash of every volume you may delete from.
import * as api from './api';
import { app } from './state.svelte';

export interface TrashItem { vol: string; id: string; name: string; kind: 'dir' | 'file'; from: string; size: number; deleted: number; replaced: boolean }
export interface TrashList { items: TrashItem[]; days: number }

export const canTrash = () => !api.shareId && !!app.info?.features.includes('trash') && app.info.volumes.some((v) => v.perms.delete);
export const loadTrash = () => api.json<TrashList>('/api/trash');

/** Restore or remove for good, one request per volume. */
export async function act(what: 'restore' | 'purge', items: TrashItem[]) {
  for (const vol of new Set(items.map((i) => i.vol)))
    await api.post(`/api/${what}`, { dir: vol, ids: items.filter((i) => i.vol === vol).map((i) => i.id) });
}
