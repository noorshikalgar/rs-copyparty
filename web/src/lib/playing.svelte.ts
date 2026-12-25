// One player, one playing list. A video is either in the viewer (full) or in the small player (corner), never in both:
// they hand it over at the second it was at. The list is the folder's videos or songs, plus what the person adds.
import { app, go } from './state.svelte';
import { player, preview, toast, type Track } from './layers.svelte';
import { join, parent } from './api';
import { kind } from './format';
import type { Entry } from './api';
import { FileX } from '@lucide/svelte';

const AUTO = 'rcp.play-next', SIDE = 'rcp.player-right', LIST = 'rcp.player-list';
const read = (k: string, d: boolean) => {
  try {
    return (localStorage.getItem(k) ?? (d ? '1' : '0')) === '1';
  } catch {
    return d;
  }
};
const write = (k: string, v: boolean) => {
  try {
    localStorage.setItem(k, v ? '1' : '0');
  } catch {
    /* until the page is closed, then */
  }
};
export const play = $state({ auto: read(AUTO, true), right: read(SIDE, true), list: read(LIST, true) });
/** The order made in the viewer. Kept apart from the small player's list, which may be waiting, paused, with other files. */
export const viewer = $state({ list: null as Track[] | null });
export const toggleAuto = () => write(AUTO, (play.auto = !play.auto));
/** The list beside the big video. */
export const showList = (on: boolean) => write(LIST, (play.list = on));
export const toggleSide = () => write(SIDE, (play.right = !play.right));

export const isMedia = (x: Entry) => kind(x) === 'audio' || kind(x) === 'video';
const track = (x: Entry): Track => ({ path: join(app.path, x.name), name: x.name, video: kind(x) === 'video' });
const folder = (k: 'audio' | 'video') => app.items.filter((x) => kind(x) === k).map(track);

export function playSong(x: Entry) {
  player.queue = folder('audio');
  player.track = track(x);
}
const inside = (list: Track[] | null, path: string) => !!list?.some((q) => q.path === path);
/** The list a video in the viewer belongs to: the playing list if it is in it, else its folder. */
export function videoList(path: string): Track[] {
  if (inside(viewer.list, path)) return viewer.list!;
  return inside(player.queue, path) ? player.queue : folder('video');
}
/** Another order, or one less, while the video at `path` is in the viewer. */
export function setVideoList(path: string, list: Track[]) {
  if (viewer.list || !inside(player.queue, path)) viewer.list = list;
  else player.queue = list;
}
/** What follows by itself. Songs go round, as they always did; a list with a video ends at its end. */
export function following(list: Track[], path: string): Track | null {
  const i = list.findIndex((q) => q.path === path);
  if (i < 0 || list.length < 2) return null;
  return list[i + 1] ?? (list.some((q) => q.video) ? null : list[0]);
}
/** From the viewer to the corner. The caller closes the viewer. */
export function minimise(path: string, name: string, t: number, still: boolean) {
  player.queue = videoList(path);
  viewer.list = null;
  player.t = t;
  player.still = still;
  player.track = { path, name, video: true };
}
export function stopPlayer() {
  player.track = null;
  player.queue = [];
  player.t = 0;
  player.still = false;
}

/** Show a video in the viewer, in whatever folder it is. */
export async function openTrack(t: Track) {
  const dir = parent(t.path);
  const list = player.queue, own = viewer.list;
  if (dir !== app.path) {
    preview.name = null;
    await go(dir);
  }
  const i = app.path === dir ? app.reveal(t.name) : -1;
  if (i < 0) return void toast(`“${t.name}” isn’t there any more.`, { icon: FileX, kind: 'warn' });
  app.selectOnly(i);
  preview.name = t.name;
  player.queue = list;
  viewer.list = own;
}

/** What of the selection can still be added to the playing list. */
export const addable = (items: Entry[]) => {
  const has = new Set(player.queue.map((q) => q.path));
  return items.filter((x) => isMedia(x) && !has.has(join(app.path, x.name))).map(track);
};
export function addToList(items: Entry[]) {
  const more = addable(items);
  player.queue = [...player.queue, ...more];
  toast(more.length === 1 ? `Added “${more[0].name}” to the playing list` : `Added ${more.length} files to the playing list`, { kind: 'ok' });
}
export function dropFromList(t: Track) {
  const nextUp = t.path === player.track?.path ? following(player.queue, t.path) : null;
  const now = t.path === player.track?.path;
  player.queue = player.queue.filter((q) => q.path !== t.path);
  if (!now) return;
  if (nextUp) player.track = nextUp;
  else stopPlayer();
}

/** "Next in 5 s", before one video follows another: enough time to say no. */
export class NextUp {
  track = $state.raw<Track | null>(null);
  left = $state(0);
  #timer = 0;
  #go: (t: Track) => void = () => {};
  start(t: Track, go: (t: Track) => void) {
    this.cancel();
    this.track = t;
    this.left = 5;
    this.#go = go;
    this.#timer = window.setInterval(() => (this.left > 1 ? this.left-- : this.now()), 1000);
  }
  now() {
    const t = this.track;
    this.cancel();
    if (t) this.#go(t);
  }
  cancel() {
    clearInterval(this.#timer);
    this.track = null;
  }
}
