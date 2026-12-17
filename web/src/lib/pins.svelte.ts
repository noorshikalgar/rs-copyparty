// Pinned folders and sidebar sections.
//
// - Sections come from the config (`section = "Family"` on a volume) and are the same for everyone.
// - Pins are personal: kept per user in this browser (moves to the server once sessions are stored, P8).
//   A pin may join a section, either one from the config or one the user makes; with none it sits under "Pinned".
// - Collapsed sections are remembered per user too.

import { Folder, PinOff, FolderPlus, Check, Layers } from '@lucide/svelte';
import { app } from './state.svelte';
import { openMenu, toast, nameDlg, type MenuItem } from './layers.svelte';
import type { Volume } from './api';

export interface Pin {
  path: string;
  name: string;
  section: string | null;
}

export const pins = $state({ list: [] as Pin[], closed: [] as string[], owner: '' });

const key = () => `rcp.pins.${app.user ?? '~'}`;

/** Load the pins of whoever is signed in now. Call when the user changes. */
export function loadPins() {
  const owner = app.user ?? '~';
  if (pins.owner === owner) return;
  let saved: { list?: Pin[]; closed?: string[] } = {};
  try {
    saved = JSON.parse(localStorage.getItem(key()) ?? '{}');
  } catch {
    /* broken storage: start empty */
  }
  pins.list = Array.isArray(saved.list) ? saved.list.filter((p) => typeof p?.path === 'string') : [];
  pins.closed = Array.isArray(saved.closed) ? saved.closed : [];
  pins.owner = owner;
}

function save() {
  try {
    localStorage.setItem(key(), JSON.stringify({ list: pins.list, closed: pins.closed }));
  } catch {
    /* private mode: pins last until reload */
  }
}

export const isPinned = (path: string) => pins.list.some((p) => p.path === path);

export function pin(path: string, name: string) {
  if (isPinned(path) || !path) return;
  pins.list.push({ path, name, section: null });
  save();
  toast(`Pinned ${name} to the sidebar`, { icon: Folder, kind: 'ok' });
}

export function unpin(path: string) {
  pins.list = pins.list.filter((p) => p.path !== path);
  save();
}

export function togglePin(path: string, name: string) {
  if (isPinned(path)) unpin(path);
  else pin(path, name);
}

function setSection(path: string, section: string | null) {
  const p = pins.list.find((x) => x.path === path);
  if (!p) return;
  p.section = section;
  if (section) pins.closed = pins.closed.filter((s) => s !== section);
  save();
}

export function toggleSection(name: string) {
  pins.closed = pins.closed.includes(name) ? pins.closed.filter((s) => s !== name) : [...pins.closed, name];
  save();
}

export interface Group {
  /** Header label; "" for the volumes with no section (header "Volumes"). */
  label: string;
  volumes: Volume[];
  pins: Pin[];
}

/** Sidebar groups, in order: Pinned, Volumes, then each named section (config order, then the user's own). */
export function groups(volumes: Volume[]): Group[] {
  const out: Group[] = [{ label: 'Pinned', volumes: [], pins: [] }, { label: '', volumes: [], pins: [] }];
  const by = (label: string) => {
    let g = out.find((x) => x.label === label);
    if (!g) out.push((g = { label, volumes: [], pins: [] }));
    return g;
  };
  for (const v of volumes) by(v.section ?? '').volumes.push(v);
  for (const p of pins.list) by(p.section ?? 'Pinned').pins.push(p);
  return out.filter((g) => g.volumes.length || g.pins.length);
}

/** Every section label in use (config + the user's), for "Move to section". */
export function sectionNames(volumes: Volume[]) {
  return groups(volumes).map((g) => g.label).filter((l) => l && l !== 'Pinned');
}

/** Right-click on a pin in the sidebar. */
export function pinMenu(p: Pin, x: number, y: number, opts: Parameters<typeof openMenu>[3] = {}) {
  const names = sectionNames(app.info?.volumes ?? []);
  const items: MenuItem[] = [
    { label: 'Unpin', icon: PinOff, run: () => unpin(p.path) },
    { sep: true },
    { label: 'Under Pinned', icon: p.section === null ? Check : Layers, run: () => setSection(p.path, null) },
    ...names.map((n) => ({ label: `Under ${n}`, icon: p.section === n ? Check : Layers, run: () => setSection(p.path, n) })),
    {
      label: 'New section…', icon: FolderPlus,
      run: () =>
        Object.assign(nameDlg, {
          open: true, title: 'New section', icon: Layers, value: '', ok: 'Create',
          run: async (name: string) => {
            if (name.length > 40) throw new Error('Keep it under 40 characters.');
            if (name.toLowerCase() === 'pinned' || name.toLowerCase() === 'volumes') throw new Error('That name is taken by the sidebar.');
            setSection(p.path, name);
          },
        }),
    },
  ];
  openMenu(items, x, y, opts);
}
