// App state + navigation. One store, plain methods; components read it directly.
import { SvelteSet } from 'svelte/reactivity';
import * as api from './api';
import { loadPrefs, savePrefs, type Prefs } from './prefs';

export type SortKey = Prefs['sort']['key'];
const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
const prefs = loadPrefs();

class Store {
  info = $state<api.Info | null>(null);
  /** The folder the user asked for. */
  path = $state('');
  /** The folder whose entries are on screen (can lag `path` while loading). */
  shownPath = $state<string | null>(null);
  entries = $state.raw<api.Entry[]>([]);
  loading = $state(false);
  /** Loading for more than 150 ms: only then show progress, so fast loads never flash. */
  slow = $state(false);
  error = $state<api.ApiError | null>(null);
  fetchedAt = $state(0);

  sel = new SvelteSet<string>();
  cur = $state(0);
  anchor = 0;

  view = $state<Prefs['view']>(prefs.view);
  sort = $state<Prefs['sort']>(prefs.sort);
  theme = $state<Prefs['theme']>(prefs.theme);
  /** Keyboard user: show focus rings. Cleared on the next pointer press. */
  kb = $state(false);

  /** The list on screen belongs to another folder (navigation in flight): item actions must wait. */
  stale = $derived(this.shownPath !== this.path);
  volume = $derived(this.info?.volumes[0] ?? null);
  readOnly = $derived(this.volume?.read_only ?? true);
  volName = $derived(this.volume?.name ?? 'Files');

  items = $derived.by(() => {
    const { key, dir } = this.sort;
    return [...this.entries].sort(
      (a, b) =>
        (a.kind === b.kind ? 0 : a.kind === 'dir' ? -1 : 1) ||
        dir *
          (key === 'name'
            ? collator.compare(a.name, b.name)
            : key === 'size'
              ? a.size - b.size
              : (a.modified ?? 0) - (b.modified ?? 0)) ||
        collator.compare(a.name, b.name),
    );
  });

  savePrefs() {
    savePrefs({ view: this.view, sort: $state.snapshot(this.sort), theme: this.theme });
  }

  // ----- selection -----
  selectOnly(i: number) {
    this.sel.clear();
    const it = this.items[i];
    if (it) this.sel.add(it.name);
    this.cur = this.anchor = i;
  }
  toggle(i: number) {
    const n = this.items[i]?.name;
    if (n == null) return;
    if (this.sel.has(n)) this.sel.delete(n);
    else this.sel.add(n);
    this.cur = this.anchor = i;
  }
  range(to: number) {
    const [a, b] = [Math.min(this.anchor, to), Math.max(this.anchor, to)];
    this.sel.clear();
    for (const it of this.items.slice(a, b + 1)) this.sel.add(it.name);
    this.cur = to;
  }
  selectAll() {
    for (const it of this.items) this.sel.add(it.name);
  }
  /** What an action applies to: the selection, or else the item under the cursor. */
  targets(): api.Entry[] {
    if (this.sel.size) return this.items.filter((x) => this.sel.has(x.name));
    const it = this.items[this.cur];
    return it ? [it] : [];
  }
}

export const app = new Store();

// ----- navigation -----
const cache = new Map<string, api.Entry[]>();
let ctrl: AbortController | null = null;

/** Every folder seen this session; the palette uses it to jump. */
export const seenDirs = new SvelteSet<string>(['']);

export function go(path: string, { push = true, focus }: { push?: boolean; focus?: string } = {}) {
  const from = app.path;
  app.path = path;
  if (push) {
    const url = api.dirUrl(path);
    if (location.pathname !== url) history.pushState(null, '', url);
  }
  // Going up puts the cursor back on the folder you came from.
  const inside = path ? path + '/' : '';
  const back = focus ?? (from !== path && from.startsWith(inside) ? from.slice(inside.length).split('/')[0] : undefined);
  const cached = cache.get(path);
  if (cached) show(path, cached, back);
  return refresh(back, !cached);
}

function show(path: string, entries: api.Entry[], focusName?: string) {
  app.sel.clear();
  app.entries = entries;
  app.shownPath = path;
  app.error = null;
  const i = focusName ? app.items.findIndex((x) => x.name === focusName) : -1;
  app.cur = app.anchor = Math.max(0, i);
}

export async function refresh(focusName?: string, fresh = false) {
  ctrl?.abort();
  const c = (ctrl = new AbortController());
  const path = app.path;
  app.loading = true;
  const slowT = setTimeout(() => ctrl === c && (app.slow = true), 150);
  try {
    const l = await api.ls(path, c.signal);
    cache.set(path, l.entries);
    seenDirs.add(path);
    for (const e of l.entries) if (e.kind === 'dir') seenDirs.add(api.join(path, e.name));
    if (app.path !== path) return;
    if (fresh || app.shownPath !== path) {
      show(path, l.entries, focusName);
    } else {
      // Quiet refresh: keep the cursor on the same item and drop vanished names from the selection.
      const keep = app.items[app.cur]?.name;
      app.entries = l.entries;
      const names = new Set(l.entries.map((e) => e.name));
      for (const n of [...app.sel]) if (!names.has(n)) app.sel.delete(n);
      const i = keep ? app.items.findIndex((x) => x.name === keep) : -1;
      app.cur = Math.max(0, Math.min(i >= 0 ? i : app.cur, app.items.length - 1));
    }
    app.fetchedAt = Date.now();
    app.error = null;
  } catch (e) {
    if ((e as Error).name === 'AbortError') return;
    if (app.path !== path) return;
    app.error = e as api.ApiError;
    if (app.shownPath !== path) {
      app.entries = [];
      app.shownPath = path;
      app.sel.clear();
    }
  } finally {
    clearTimeout(slowT);
    if (ctrl === c) {
      app.loading = false;
      app.slow = false;
    }
  }
}

export function openItem(i: number, preview: (i: number) => void) {
  const it = app.items[i];
  if (!it) return;
  if (it.kind === 'dir') go(api.join(app.path, it.name));
  else preview(i);
}

export function up() {
  if (app.path) go(api.parent(app.path));
}

export async function loadInfo() {
  try {
    app.info = await api.getInfo();
  } catch {
    /* the listing shows the connection problem */
  }
}
