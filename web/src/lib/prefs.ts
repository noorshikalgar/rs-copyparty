// User choices that survive a reload. Storage can be blocked (private mode, file:// pages),
// so every access is guarded: a failed save must never break the UI.

export interface Prefs {
  view: 'list' | 'grid';
  sort: { key: 'name' | 'size' | 'modified'; dir: 1 | -1 };
  theme: 'dark' | 'light' | 'system';
}
const KEY = 'rcp.prefs';
const DEFAULTS: Prefs = { view: 'list', sort: { key: 'name', dir: 1 }, theme: 'system' };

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
