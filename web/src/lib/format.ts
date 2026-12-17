import type { Entry } from './api';

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];

/** Decimal units, like file managers on every OS. Value and unit are split so the unit can be dimmer. */
export function size(n: number): { value: string; unit: string } {
  let i = 0;
  while (n >= 1000 && i < UNITS.length - 1) {
    n /= 1000;
    i++;
  }
  const value = i === 0 ? String(n) : n < 10 ? n.toFixed(1) : String(Math.round(n));
  return { value, unit: UNITS[i] };
}
export const sizeText = (n: number) => {
  const s = size(n);
  return `${s.value} ${s.unit}`;
};

export function ago(t: number | null, now = Date.now()): string {
  if (t == null) return '—';
  const s = (now - t) / 1000;
  if (s < 0) return exactDate(t);
  if (s < 60) return 'just now';
  if (s < 3600) return `${Math.round(s / 60)} min ago`;
  if (s < 86400) return `${Math.round(s / 3600)} h ago`;
  if (s < 7 * 86400) return `${Math.round(s / 86400)} d ago`;
  return exactDate(t);
}
function exactDate(t: number) {
  const d = new Date(t);
  const sameYear = d.getFullYear() === new Date().getFullYear();
  return d.toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: sameYear ? undefined : 'numeric' });
}
export const exact = (t: number | null) =>
  t == null ? 'Unknown time' : new Date(t).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });

export type FileKind = 'dir' | 'image' | 'audio' | 'video' | 'archive' | 'code' | 'text' | 'pdf' | 'file';
const EXT: Record<string, FileKind> = {};
const add = (k: FileKind, list: string) => list.split(' ').forEach((e) => (EXT[e] = k));
add('image', 'jpg jpeg png gif webp avif bmp svg ico heic heif');
add('audio', 'mp3 flac ogg opus m4a aac wav');
add('video', 'mp4 webm mov mkv m4v');
add('archive', 'zip tar gz tgz zst xz 7z rar bz2');
add('code', 'rs js ts py sh go c h cpp java toml yaml yml json css html svelte sql ps1 bat');
add('text', 'md txt log csv ini conf');
add('pdf', 'pdf');

export function kind(e: Pick<Entry, 'name' | 'kind'>): FileKind {
  if (e.kind === 'dir') return 'dir';
  const dot = e.name.lastIndexOf('.');
  return dot > 0 ? (EXT[e.name.slice(dot + 1).toLowerCase()] ?? 'file') : 'file';
}
/** Browsers can play these natively. */
export const playable = (k: FileKind, name: string) =>
  (k === 'audio' && !/\.(aac)$/i.test(name)) || (k === 'video' && !/\.(mkv)$/i.test(name));
