// Share links, both sides.
// - Visitor: the page is /s/<id>/…  (api.shareId is set); `visit` holds what the server said about the link.
// - Owner: `shareDlg` drives the dialog that makes links and lists them.

import * as api from './api';

export interface ShareInfo {
  name: string;
  dir: boolean;
  owner: string;
  expires: number | null;
  locked: boolean;
}

export interface ShareOut {
  id: string;
  url: string;
  name: string;
  path: string;
  dir: boolean;
  created: number;
  expires: number | null;
  password: boolean;
  expired: boolean;
  owner: string;
}

export const visit = $state({ info: null as ShareInfo | null, error: null as api.ApiError | null });

export const shareDlg = $state({
  open: false,
  /** 'new': make a link for `path`; 'list': the user's links; 'all': every link on volumes the user is admin of. */
  mode: 'new' as 'new' | 'list' | 'all',
  path: '',
  name: '',
  dir: false,
});

export function openShare(path: string, name: string, dir: boolean) {
  Object.assign(shareDlg, { open: true, mode: 'new', path, name, dir });
}
export function openShares(all = false) {
  Object.assign(shareDlg, { open: true, mode: all ? 'all' : 'list' });
}

export const createShare = (path: string, hours: number | null, password: string) =>
  api.post<ShareOut>('/api/shares', { path, hours, password: password || null });
export const myShares = (all = false) => api.json<ShareOut[]>(all ? '/api/shares?all=true' : '/api/shares');
export const removeShare = (id: string) => api.json<void>(`/api/shares/${id}`, undefined, { method: 'DELETE' });
export const unlockShare = (password: string) => api.post<void>(`/api/s/${api.shareId}/unlock`, { password });

/** "in 23 hours", "in 6 days", "expired". */
export function untilText(ms: number | null): string {
  if (ms == null) return 'Never expires';
  const left = ms - Date.now();
  if (left <= 0) return 'Expired';
  const h = left / 3_600_000;
  if (h < 1) return `Expires in ${Math.max(1, Math.round(left / 60_000))} min`;
  if (h < 48) return `Expires in ${Math.round(h)} h`;
  return `Expires in ${Math.round(h / 24)} days`;
}
