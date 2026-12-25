// App state + navigation. One store, plain methods; components read it directly.
import { SvelteSet } from 'svelte/reactivity';
import * as api from './api';
import { fileType, typeOrder, ext, type FileType } from './format';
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
  /** What the signed-in user (or a visitor) may do in the folder on screen. */
  perms = $state.raw<api.Perms>(api.NO_PERMS);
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
  rail = $state<Prefs['rail']>(prefs.rail);
  layout = $state<Prefs['layout']>(prefs.layout);
  details = $state<Prefs['details']>(prefs.details);
  /** Touch: a long press started picking, so a tap adds or removes instead of opening. Ends with the selection. */
  picking = $state(false);
  /** Keyboard user: show focus rings. Cleared on the next pointer press. */
  kb = $state(false);

  /** The list on screen belongs to another folder (navigation in flight): item actions must wait. */
  stale = $derived(this.shownPath !== this.path);
  /** The volume the current folder lives in: the deepest mount that contains it. */
  volume = $derived.by(() => {
    const p = this.path;
    let best: api.Volume | null = null;
    for (const v of this.info?.volumes ?? []) {
      const inside = v.url === '' || p === v.url || p.startsWith(v.url + '/');
      if (inside && (!best || v.url.length > best.url.length)) best = v;
    }
    return best;
  });
  volName = $derived(this.volume?.name ?? this.info?.volumes[0]?.name ?? 'Files');
  user = $derived(this.info?.user ?? null);
  /** Name for the top of the tree: the root volume, or "Volumes" when "/" only holds other volumes. */
  rootName = $derived(this.info?.volumes.find((v) => v.url === '')?.name ?? 'Volumes');
  /** A folder that only leads to volumes (e.g. "private" above "private/noor"). */
  virtual = $derived(!this.perms.read && !this.perms.write && this.entries.length > 0 && this.entries.every((e) => e.mount));
  /** Why an action needing `perm` (and server feature `feature`) can't run here, or null when it can. One sentence, no full stop. */
  why(perm: keyof api.Perms, feature: string, what: string, noun: string): string | null {
    if (this.virtual) return 'This folder only holds volumes. Open one first';
    if (!this.perms[perm]) {
      if (!this.perms.write && !this.info?.accounts) return `${this.volName} is read-only`;
      if (!this.perms.write && !this.user) return `${this.volName} is read-only for visitors`;
      if (!this.perms.write) return `Your account can only view ${this.volName}`;
      return `Your account can’t ${what} in ${this.volName}`;
    }
    if (!this.info?.features.includes(feature)) return `${noun} arrives in a later version of rs-copyparty`;
    return null;
  }
  writeWhy = $derived(this.why('write', 'upload', 'upload', 'Uploading'));
  readOnly = $derived(this.writeWhy !== null);
  /** Files can be dropped in, but what is inside stays hidden. */
  uploadOnly = $derived(this.perms.write && !this.perms.read);
  /** The access badge: a short label, and a tip that promises only what is really allowed. */
  accessLabel = $derived.by(() => {
    const { move, delete: del } = this.perms;
    if (this.uploadOnly) return { label: 'Upload only', tip: 'You can add files here, but not see what is inside' };
    if (move && del) return { label: 'Read & write', tip: 'You can upload, rename, move and delete here' };
    if (move) return { label: 'Upload & rename', tip: 'You can upload, rename and move here, but not delete' };
    if (del) return { label: 'Upload & delete', tip: 'You can upload and delete here, but not rename or move' };
    return { label: 'View & upload', tip: 'You can look and upload here, but not rename, move or delete' };
  });

  /** Everything in the folder, sorted. `items` is what is on screen: this, minus what the filter hides. */
  all = $derived.by(() => {
    const { key, dir } = this.sort;
    return [...this.entries].sort(
      (a, b) =>
        (a.kind === b.kind ? 0 : a.kind === 'dir' ? -1 : 1) ||
        dir *
          (key === 'name'
            ? collator.compare(a.name, b.name)
            : key === 'type'
              ? typeOrder(fileType(a)) - typeOrder(fileType(b)) || collator.compare(ext(a), ext(b))
              : key === 'size'
                ? a.size - b.size
                : (a.modified ?? 0) - (b.modified ?? 0)) ||
        collator.compare(a.name, b.name),
    );
  });

  // ----- filter by type -----
  /** File types to show; empty shows everything. Lives as long as you stay in the folder. */
  filter = new SvelteSet<FileType>();
  /** Folders always stay, so a filter never blocks the way. */
  items = $derived(this.filter.size ? this.all.filter((x) => x.kind === 'dir' || this.filter.has(fileType(x))) : this.all);
  fileCount = $derived(this.entries.filter((x) => x.kind === 'file').length);
  /** The file types in this folder and how many of each, in the fixed order. */
  types = $derived.by(() => {
    const n = new Map<FileType, number>();
    for (const x of this.entries) if (x.kind === 'file') n.set(fileType(x), (n.get(fileType(x)) ?? 0) + 1);
    return [...n].sort((a, b) => typeOrder(a[0]) - typeOrder(b[0]));
  });
  setFilter(types: Iterable<FileType>) {
    const at = this.items[this.cur];
    this.filter.clear();
    for (const t of types) this.filter.add(t);
    // Never keep a hidden file selected: Delete would take something nobody can see.
    if (this.sel.size) {
      const shown = new Set(this.items.map((x) => x.name));
      for (const n of [...this.sel]) if (!shown.has(n)) this.sel.delete(n);
    }
    // The cursor stays on a file that is still there. Otherwise it goes to the first file, not to a folder
    // that only stayed as a way through, so Enter opens what was asked for.
    const i = at && (at.kind === 'file' || !this.filter.size || this.sel.has(at.name)) ? this.items.indexOf(at) : -1;
    this.cur = this.anchor = Math.max(0, i >= 0 ? i : this.items.findIndex((x) => x.kind === 'file'));
  }
  toggleType(t: FileType) {
    const f = new Set(this.filter);
    if (!f.delete(t)) f.add(t);
    this.setFilter(f.size === this.types.length ? [] : f);
  }
  /** Drop types that are no longer in the folder, so a filter can't leave an empty list behind. */
  pruneFilter() {
    if (!this.filter.size) return;
    const here = new Set(this.types.map(([t]) => t));
    for (const t of [...this.filter]) if (!here.has(t)) this.filter.delete(t);
  }
  /** Position of an item on screen; lifts the filter when that hides it. */
  reveal(name: string): number {
    if (!this.items.some((x) => x.name === name) && this.all.some((x) => x.name === name)) this.filter.clear();
    return this.items.findIndex((x) => x.name === name);
  }

  savePrefs() {
    savePrefs({ view: this.view, sort: $state.snapshot(this.sort), theme: this.theme, rail: this.rail, layout: this.layout, details: this.details });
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
    // With a filter on, "all" means the files asked for, not the folders that only stay as a way through.
    for (const it of this.items) if (!this.filter.size || it.kind === 'file') this.sel.add(it.name);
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
const cache = new Map<string, { entries: api.Entry[]; perms: api.Perms }>();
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
  if (cached) show(path, cached.entries, cached.perms, back);
  return refresh(back, !cached);
}

function show(path: string, entries: api.Entry[], perms: api.Perms, focusName?: string) {
  app.sel.clear();
  app.picking = false;
  if (app.shownPath !== path) app.filter.clear();
  app.entries = entries;
  app.pruneFilter();
  app.perms = perms;
  app.shownPath = path;
  app.error = null;
  const i = focusName ? app.reveal(focusName) : -1;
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
    cache.set(path, { entries: l.entries, perms: l.perms });
    seenDirs.add(path);
    for (const e of l.entries) if (e.kind === 'dir') seenDirs.add(api.join(path, e.name));
    if (app.path !== path) return;
    if (fresh || app.shownPath !== path) {
      show(path, l.entries, l.perms, focusName);
    } else {
      // Quiet refresh: keep the cursor on the same item and drop vanished names from the selection.
      const keep = app.items[app.cur]?.name;
      app.entries = l.entries;
      app.pruneFilter();
      app.perms = l.perms;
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
    const err = (app.error = e as api.ApiError);
    if (app.shownPath !== path || err.status === 401 || err.status === 403) {
      // An access error replaces the list: never keep showing what this user may no longer see.
      app.entries = [];
      app.filter.clear();
      app.perms = api.NO_PERMS;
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

/** Who is signed in changed: what each folder shows may differ now. */
export async function identityChanged() {
  cache.clear();
  seenDirs.clear();
  seenDirs.add('');
  await Promise.all([loadInfo(), refresh(app.items[app.cur]?.name, true)]);
}
