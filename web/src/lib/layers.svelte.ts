// Floating layers: menus, toasts, preview, palette, player. Only one menu at a time.
import type { Component } from 'svelte';
import type { Entry } from './api';

export interface MenuItem {
  label?: string;
  icon?: Component<any>;
  kbd?: string;
  danger?: boolean;
  disabled?: boolean;
  /** Shown under a disabled item: why it can't run. */
  why?: string;
  run?: () => void;
  sep?: boolean;
  /** A tick box: the menu stays open while ticking. */
  check?: () => boolean;
  /** Where you are now. */
  on?: boolean;
  /** Quiet text on the right (a count). */
  note?: string;
}

export const menu = $state({
  open: false,
  items: [] as MenuItem[],
  x: 0,
  y: 0,
  /** Opened from the keyboard: highlight the first item. */
  fromKey: false,
  /** Anchor point for flipping (the opposite edge of the trigger). */
  flipX: undefined as number | undefined,
  flipY: undefined as number | undefined,
  alignRight: false,
  returnFocus: null as HTMLElement | null,
});

export function openMenu(
  items: MenuItem[],
  x: number,
  y: number,
  opts: { focusAfter?: HTMLElement | null; fromKey?: boolean; flipX?: number; flipY?: number; alignRight?: boolean } = {},
) {
  Object.assign(menu, {
    open: true,
    items,
    x,
    y,
    fromKey: !!opts.fromKey,
    flipX: opts.flipX,
    flipY: opts.flipY,
    alignRight: !!opts.alignRight,
    returnFocus: opts.focusAfter ?? (document.activeElement as HTMLElement | null),
  });
}
export function closeMenu() {
  if (!menu.open) return;
  menu.open = false;
  menu.returnFocus?.focus({ preventScroll: true });
}

// ----- toasts -----
export interface Toast {
  id: number;
  msg: string;
  icon?: Component<any>;
  kind?: 'ok' | 'warn';
  action?: { label: string; kbd?: string; run: () => void };
  ms: number;
  /** 0 to 1: the bar shows this and the toast stays until it is dismissed. */
  progress?: number;
}
let tid = 0;
export const toasts = $state<Toast[]>([]);
export function toast(msg: string, opts: Partial<Omit<Toast, 'id' | 'msg'>> = {}) {
  toasts.push({ id: ++tid, msg, ms: 4000, ...opts });
  while (toasts.length > 3) toasts.shift();
  return tid;
}
export function dismiss(id: number) {
  const i = toasts.findIndex((t) => t.id === id);
  if (i >= 0) toasts.splice(i, 1);
}

// ----- preview / palette / player -----
/** The open file, by name: the list may be re-sorted or refreshed while it is open. */
export const preview = $state({ name: null as string | null });
/** `start`: open it with the biggest files. */
export const palette = $state({ open: false, start: '' as '' | 'size' });
/** Sign-in dialog. `reason` says what the user was trying to reach, if anything. */
export const signin = $state({ open: false, reason: '' });
/** Name dialog (New folder, Rename): `run` does the work and throws an Error whose message is shown. */
export const nameDlg = $state({
  open: false,
  title: '',
  icon: null as unknown as Component<any>,
  value: '',
  ok: 'Save',
  run: (async () => {}) as (name: string) => Promise<void>,
});
export const driveHelp = $state({ open: false });
export const settings = $state({ open: false });
export const trash = $state({ open: false });
/** `convert`: only formats that many devices can't open. */
export const picsDlg = $state({ open: false, names: [] as string[], convert: false });
export const moveDlg = $state({ open: false, paths: [] as string[], copy: false });
export interface Track { path: string; name: string; video?: boolean }
/** The one player for music and video. `t`: where it is, in seconds. `still`: it was paused when it was handed over
 *  between the big and the small player; whoever takes it resets that. See playing.svelte.ts. */
export const player = $state({
  track: null as Track | null,
  queue: [] as Track[],
  t: 0,
  still: false,
});
export type { Entry };
