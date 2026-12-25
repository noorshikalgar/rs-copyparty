// Themes: four built in (tokens in app.css) and the server's user themes (/api/themes, from <state>/themes/*.toml).
// A user theme sits on a built-in base: the base sets data-theme, the theme's colours go on <html> as inline tokens.

import * as api from './api';

export interface UserTheme {
  id: string;
  name: string;
  base: 'dark' | 'light';
  colors: Record<string, string>;
  logo: string[];
  warnings: string[];
}
export type Builtin = 'dark' | 'black' | 'graphite' | 'light';
export const BUILTIN: { id: Builtin; name: string; dark: boolean }[] = [
  { id: 'black', name: 'Black metal', dark: true },
  { id: 'graphite', name: 'Graphite', dark: true },
  { id: 'dark', name: 'Dark', dark: true },
  { id: 'light', name: 'Light', dark: false },
];
/** Tokens a user theme may set (same list as the server's). */
const TOKENS = ['bg', 'surface', 'raise', 'hover', 'sel', 'line', 'line2', 'text', 'text2', 'text3', 'accent', 'on-accent', 'ok', 'warn', 'danger', 'folder-fill', 'folder-line', 'logo-tile', 'logo-edge'];
const DERIVED = ['accent-soft', 'logo-a', 'logo-b', 'logo-c'];

export const themes = $state({ user: [] as UserTheme[] });

export async function loadThemes() {
  try {
    themes.user = await api.json<UserTheme[]>('/api/themes');
  } catch {
    themes.user = [];
  }
}

export const userId = (id: string) => `user:${id}`;
export const findUser = (pref: string) => (pref.startsWith('user:') ? themes.user.find((t) => userId(t.id) === pref) : undefined);

/** Display name for a theme pref ("system" → "System"). */
export function themeName(pref: string): string {
  if (pref === 'system') return 'System';
  return BUILTIN.find((b) => b.id === pref)?.name ?? findUser(pref)?.name ?? 'Black metal';
}

function rgba(hex: string, a: number) {
  let h = hex.slice(1);
  if (h.length === 3) h = [...h].map((c) => c + c).join('');
  const n = parseInt(h, 16);
  return `rgba(${n >> 16}, ${(n >> 8) & 255}, ${n & 255}, ${a})`;
}

/** Put a theme on the page; returns the built-in base that is showing. A removed user theme falls back to black metal. */
export function applyTheme(pref: string, sys: 'dark' | 'light'): Builtin {
  const root = document.documentElement;
  for (const t of [...TOKENS, ...DERIVED]) root.style.removeProperty(`--${t}`);
  let base: Builtin = pref === 'system' ? sys : BUILTIN.some((b) => b.id === pref) ? (pref as Builtin) : 'black';
  const u = findUser(pref);
  if (u) {
    base = u.base;
    for (const [k, v] of Object.entries(u.colors)) root.style.setProperty(`--${k}`, v);
    if (u.colors.accent) root.style.setProperty('--accent-soft', rgba(u.colors.accent, 0.16));
    const [a, b = a, c = b] = u.logo;
    if (a) {
      root.style.setProperty('--logo-a', a);
      root.style.setProperty('--logo-b', b);
      root.style.setProperty('--logo-c', c);
    }
  }
  root.dataset.theme = base;
  document.querySelector('meta[name="theme-color"]')?.setAttribute('content', getComputedStyle(root).getPropertyValue('--surface').trim());
  return base;
}

/** A starter file for "Make your own". */
export const TEMPLATE = `# Save as themes/forest.toml next to the server's config.
name = "Forest"
base = "dark"   # "dark" or "light": missing colours come from it
logo = ["#14532d", "#22c55e", "#bef264"]   # brand icon gradient

[colors]
bg = "#07110b"
surface = "#0c1a11"
sel = "#12301d"
text = "#e6f2e9"
text3 = "#8fb39a"
accent = "#4ade80"
on-accent = "#04140a"
`;
