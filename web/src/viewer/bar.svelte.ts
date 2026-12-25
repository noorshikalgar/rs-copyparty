// What the file on screen adds to the viewer's frame: its buttons, its keys, and (inside a zip) its own way back.
import type { Snippet } from 'svelte';
import type { FileKind } from '../lib/format';

export interface ViewFile {
  name: string;
  size: number;
  /** Where the bytes are: the server, or a blob: URL for a file taken out of a zip. */
  url: string;
  kind: FileKind;
  /** Path on the server; empty inside a zip. */
  path: string;
  modified: number | null;
}

export interface Nav {
  pos: number;
  total: number;
  step: (d: number) => void;
  list?: () => void;
}
export interface View {
  tools?: Snippet;
  /** Gets keys before the frame does. True = handled. */
  key?: (e: KeyboardEvent) => boolean;
  /** ← → do something else here (video: seek), so the frame steps with Shift + ← →. */
  ownArrows?: boolean;
  /** Something here would be lost (unsaved text). It keeps the file open and asks; `go` runs if the answer is to leave. */
  hold?: (go: () => void) => void;
  /** Being worked on: a refresh of the folder must not touch it. */
  busy?: boolean;
  /** It goes through something else than the files of the folder (video: the playing list). `list` shows it. */
  nav?: Nav;
  /** It has a full screen button of its own. */
  ownFull?: boolean;
}
export interface Outer {
  /** Escape goes back one step first. */
  back: () => void;
  nav: { pos: number; total: number; step: (d: number) => void } | null;
}

class Bar {
  view = $state.raw<View>({});
  outer = $state.raw<Outer | null>(null);
}
export const bar = new Bar();

export function useView(get: () => View) {
  $effect(() => {
    const mine = get();
    bar.view = mine;
    return () => {
      if (bar.view === mine) bar.view = {};
    };
  });
}
export function useOuter(get: () => Outer | null) {
  $effect(() => {
    const mine = get();
    bar.outer = mine;
    return () => {
      if (bar.outer === mine) bar.outer = null;
    };
  });
}

/** First `n` bytes, and how big the whole file is. */
export async function head(url: string, n: number, signal?: AbortSignal) {
  const r = await fetch(url, { headers: { range: `bytes=0-${n - 1}` }, signal });
  if (!r.ok && r.status !== 416) throw new Error(`The server answered ${r.status}.`);
  const bytes = r.status === 416 ? new Uint8Array() : new Uint8Array(await r.arrayBuffer());
  const total = Number(r.headers.get('content-range')?.split('/')[1] ?? NaN);
  return { bytes, total: Number.isFinite(total) ? total : bytes.length };
}

/** Text in the encodings people really have: UTF-8, UTF-16 with a mark, else the old Windows one. Null = not text. */
export function decode(bytes: Uint8Array, whole: boolean): string | null {
  if (bytes[0] === 0xff && bytes[1] === 0xfe) return new TextDecoder('utf-16le').decode(bytes);
  if (bytes[0] === 0xfe && bytes[1] === 0xff) return new TextDecoder('utf-16be').decode(bytes);
  if (bytes.subarray(0, 8192).includes(0)) return null;
  try {
    // A cut-off last letter is fine when only the start was read.
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes, { stream: !whole });
  } catch {
    return new TextDecoder('windows-1252').decode(bytes);
  }
}
export function isUtf8(bytes: Uint8Array): boolean {
  try {
    new TextDecoder('utf-8', { fatal: true }).decode(bytes);
    return true;
  } catch {
    return false;
  }
}

/** For files with an unknown ending: is it readable text? Stricter than decode, so binaries don't show as rubbish. */
export function looksText(bytes: Uint8Array): boolean {
  if (!bytes.length) return false;
  if ((bytes[0] === 0xff && bytes[1] === 0xfe) || (bytes[0] === 0xfe && bytes[1] === 0xff)) return true;
  if (bytes.some((b) => b === 0 || (b < 9 && b > 0) || (b > 13 && b < 27))) return false;
  try {
    new TextDecoder('utf-8', { fatal: true }).decode(bytes, { stream: true });
    return true;
  } catch {
    return false;
  }
}
