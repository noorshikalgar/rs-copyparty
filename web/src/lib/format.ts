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

export type FileKind = 'dir' | 'image' | 'audio' | 'video' | 'archive' | 'code' | 'text' | 'pdf' | 'doc' | 'font' | 'file';
const EXT: Record<string, FileKind> = {};
const add = (k: FileKind, list: string) => list.split(' ').forEach((e) => (EXT[e] = k));
add('image', 'jpg jpeg jfif png gif webp avif bmp svg ico heic heif tif tiff');
add('audio', 'mp3 flac ogg opus m4a aac wav');
add('video', 'mp4 webm mov mkv m4v avi wmv mpg mpeg 3gp');
add('archive', 'zip jar war cbz apk xpi whl epub tar gz tgz zst xz 7z rar bz2');
add('code', 'rs js mjs cjs jsx ts tsx py sh bash go c h cc cpp hpp cs java kt swift rb php pl lua r toml yaml yml json jsonc css scss less html htm xml svelte vue sql graphql ps1 bat cmd diff patch dockerfile');
add('text', 'md markdown txt log csv tsv ini conf cfg env srt vtt nfo properties');
add('doc', 'docx');
add('font', 'ttf otf woff woff2');
add('pdf', 'pdf');

export function kind(e: Pick<Entry, 'name' | 'kind'>): FileKind {
  if (e.kind === 'dir') return 'dir';
  const dot = e.name.lastIndexOf('.');
  return dot > 0 ? (EXT[e.name.slice(dot + 1).toLowerCase()] ?? 'file') : 'file';
}
/** Zip files under any name: their contents can be listed. */
export const isZip = (name: string) => /\.(zip|jar|war|cbz|apk|xpi|whl|epub)$/i.test(name);
/** Photo formats most browsers can't show; the server sends a big JPEG instead. */
export const needsServerImage = (name: string) => /\.(heic|heif|tiff?)$/i.test(name);
