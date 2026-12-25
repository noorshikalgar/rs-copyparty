// User choices that survive a reload. Storage can be blocked (private mode, file:// pages),
// so every access is guarded: a failed save must never break the UI.

export interface Prefs {
  view: 'list' | 'grid';
  sort: { key: 'name' | 'type' | 'size' | 'modified'; dir: 1 | -1 };
  /** 'system', a built-in ('dark' | 'light' | 'black' | 'graphite'), or 'user:<id>' for a theme from the server's themes folder. */
  theme: string;
  /** Sidebar: full, or icons only. */
  rail: 'full' | 'mini';
  /** Flat panes, or floating rounded islands on the background. */
  layout: 'flat' | 'islands';
  /** Right-hand details panel. */
  details: boolean;
}
const KEY = 'rcp.prefs';
const DEFAULTS: Prefs = { view: 'list', sort: { key: 'name', dir: 1 }, theme: 'black', rail: 'full', layout: 'flat', details: true };

export function loadPrefs(): Prefs {
  try {
    return { ...DEFAULTS, ...JSON.parse(localStorage.getItem(KEY) ?? '{}') };
  } catch {
    return { ...DEFAULTS };
  }
}
export function savePrefs(p: Prefs) {
  try {
    localStorage.setItem(KEY, JSON.stringify(p));
  } catch {
    /* ignore */
  }
}
