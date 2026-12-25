// Talks to the Rust server. Every failure becomes an ApiError with a stable code the UI can explain.

/** Share mode: the page is /s/<id>/…; paths are relative to the share and everything is read-only. */
export const shareId: string | null = location.pathname.match(/^\/s\/([A-Za-z0-9_-]+)(?:\/|$)/)?.[1] ?? null;
const PAGE = shareId ? `/s/${shareId}` : '';
const API = shareId ? `/api/s/${shareId}` : '/api';

export type Kind = 'dir' | 'file';
export interface Entry {
  name: string;
  kind: Kind;
  size: number;
  modified: number | null;
  /** A mounted volume (or the way to one), not a folder on disk. */
  mount?: boolean;
}
export interface Perms {
  read: boolean;
  write: boolean;
  move: boolean;
  delete: boolean;
  admin: boolean;
  get: boolean;
  dots: boolean;
}
export const NO_PERMS: Perms = { read: false, write: false, move: false, delete: false, admin: false, get: false, dots: false };
export interface Listing {
  path: string;
  perms: Perms;
  entries: Entry[];
}
export interface Volume {
  url: string;
  name: string;
  perms: Perms;
  /** Sidebar section from the config. */
  section?: string;
  free: number | null;
  total: number | null;
  /** The disk is nearly full. */
  low?: boolean;
}
export interface Info {
  version: string;
  user: string | null;
  /** The server has accounts, so signing in is possible. */
  accounts: boolean;
  /** Features this server build has (e.g. "upload"). */
  features: string[];
  volumes: Volume[];
  /** Warn below this many free bytes; null = off. */
  disk_warn?: number | null;
  /** This person may change what applies to the whole server. */
  can_set?: boolean;
}

export class ApiError extends Error {
  constructor(
    public status: number,
    public code: string,
    message: string,
  ) {
    super(message);
  }
  get offline() {
    return this.status === 0;
  }
}

export async function json<T>(url: string, signal?: AbortSignal, init: RequestInit = {}): Promise<T> {
  let res: Response;
  try {
    res = await fetch(url, { signal, ...init, headers: { accept: 'application/json', ...init.headers } });
  } catch (e) {
    if ((e as Error).name === 'AbortError') throw e;
    throw new ApiError(0, 'offline', 'Can’t reach the server.');
  }
  if (!res.ok) {
    let body: { code?: string; error?: string } = {};
    try {
      body = await res.json();
    } catch {
      /* not JSON */
    }
    throw new ApiError(res.status, body.code ?? 'http', body.error ?? `The server answered ${res.status}.`);
  }
  // 201/204 replies may have no body.
  const text = await res.text();
  return (text ? JSON.parse(text) : undefined) as T;
}

export async function getInfo(): Promise<Info> {
  if (!shareId) return json<Info>('/api/info');
  // A share looks like one read-only volume named after what was shared.
  const { visit } = await import('./share.svelte');
  try {
    const s = await json<import('./share.svelte').ShareInfo>(`/api/s/${shareId}`);
    visit.info = s;
    visit.error = null;
    return {
      version: '', user: null, accounts: false,
      features: ['upload', 'mkdir', 'move', 'delete', 'zip', 'thumbs'],
      volumes: [{ url: '', name: s.name, perms: { ...NO_PERMS, read: true, get: true }, free: null, total: null }],
    };
  } catch (e) {
    visit.error = e as ApiError;
    throw e;
  }
}
export const login = (username: string, password: string) =>
  json<void>('/api/login', undefined, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ username, password }),
  });
/** POST JSON to the API; errors become ApiError with the server's own words. */
/** Zip of `names` in folder `dir` (all of it when empty). */
export const zipUrl = (dir: string, names: string[]) =>
  `${API}/zip?` + new URLSearchParams([['dir', dir], ...names.map((n) => ['n', n])]).toString();

export interface Hit { path: string; name: string; kind: Kind; size: number; modified: number | null }
export interface SearchResults { hits: Hit[]; more: boolean; indexing: boolean }
export interface SearchFilter { ext?: string; min?: number; max?: number; after?: number; sort?: string }
export const search = (q: string, signal?: AbortSignal, f: SearchFilter = {}) => {
  const p = new URLSearchParams({ q });
  for (const [k, v] of Object.entries(f)) if (v) p.set(k, String(v));
  return json<SearchResults>(`/api/search?${p}`, signal);
};

export const post = <T>(url: string, body: unknown) =>
  json<T>(url, undefined, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
export const logout = () => json<void>('/api/logout', undefined, { method: 'POST' });
export const ls = (path: string, signal?: AbortSignal) =>
  json<Listing>(`${API}/ls?path=${encodeURIComponent(path)}`, signal);

/** "Photos/Eid 2026" → "/Photos/Eid%202026" */
export const fileUrl = (path: string) =>
  PAGE + '/' + path.split('/').filter(Boolean).map(encodeURIComponent).join('/');
const THUMBABLE = /\.(jpe?g|jfif|png|gif|webp|bmp|tiff?|heic|heif|mp4|m4v|mov|mkv|webm|avi|wmv|mpe?g|3gp)$/i;
/** Has a server thumbnail: pictures always; video and HEIC only when the server has ffmpeg. */
export const hasThumb = (k: string, name: string, info: { features: string[] } | null) =>
  (k === 'image' && (!/\.(heic|heif)$/i.test(name) || !!info?.features.includes('thumbs-video'))) ||
  (k === 'video' && !!info?.features.includes('thumbs-video'));
/** Server-made preview (check hasThumb first); SVG and the like load whole. `m` busts the cache on change. */
export const thumbUrl = (path: string, s: 320 | 640 | 2048, m?: number | null) =>
  THUMBABLE.test(path) ? `${API}/thumb?${new URLSearchParams({ path, s: String(s), m: String(m ?? 0) })}` : fileUrl(path);
/** Folder URLs end in "/" so relative links and copy-paste behave. */
export const dirUrl = (path: string) => (path ? fileUrl(path) + '/' : PAGE + '/');
export const join = (dir: string, name: string) => (dir ? `${dir}/${name}` : name);
export const parent = (path: string) => path.split('/').slice(0, -1).join('/');
export const baseName = (path: string) => path.split('/').pop() ?? '';

export function pathFromLocation(): string {
  const parts = location.pathname.split('/').filter(Boolean).slice(shareId ? 2 : 0);
  try {
    return parts.map(decodeURIComponent).join('/');
  } catch {
    return parts.join('/');
  }
}
