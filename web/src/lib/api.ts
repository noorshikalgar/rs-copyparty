// Talks to the Rust server. Every failure becomes an ApiError with a stable code the UI can explain.

export type Kind = 'dir' | 'file';
export interface Entry {
  name: string;
  kind: Kind;
  size: number;
  modified: number | null;
}
export interface Listing {
  path: string;
  entries: Entry[];
}
export interface Volume {
  url: string;
  name: string;
  read_only: boolean;
  free: number | null;
  total: number | null;
}
export interface Info {
  version: string;
  volumes: Volume[];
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

async function json<T>(url: string, signal?: AbortSignal): Promise<T> {
  let res: Response;
  try {
    res = await fetch(url, { signal, headers: { accept: 'application/json' } });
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
  return res.json() as Promise<T>;
}

export const getInfo = () => json<Info>('/api/info');
export const ls = (path: string, signal?: AbortSignal) =>
  json<Listing>(`/api/ls?path=${encodeURIComponent(path)}`, signal);

/** "Photos/Eid 2026" → "/Photos/Eid%202026" */
export const fileUrl = (path: string) =>
  '/' + path.split('/').filter(Boolean).map(encodeURIComponent).join('/');
/** Folder URLs end in "/" so relative links and copy-paste behave. */
export const dirUrl = (path: string) => (path ? fileUrl(path) + '/' : '/');
export const join = (dir: string, name: string) => (dir ? `${dir}/${name}` : name);
export const parent = (path: string) => path.split('/').slice(0, -1).join('/');
export const baseName = (path: string) => path.split('/').pop() ?? '';

export function pathFromLocation(): string {
  const parts = location.pathname.split('/').filter(Boolean);
  try {
    return parts.map(decodeURIComponent).join('/');
  } catch {
    return parts.join('/');
  }
}
