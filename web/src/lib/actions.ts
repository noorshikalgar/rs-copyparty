// What the user can do to items. Menus, keys and buttons all call these, so every path behaves the same.
import { Eye, Play, FolderOpen, Download, Link, Pencil, FolderInput, Trash2, Upload, FolderPlus, LayoutGrid, List, RefreshCw, Lock, LogIn, LogOut, Info, Pin, PinOff, FileArchive, Share2, ListFilter, HardDrive, Settings, Link2, Copy as CopyIcon, MonitorSmartphone, PackageOpen, ImageDown, ImageUp, Files, ListPlus } from '@lucide/svelte';
import { openShare, openShares } from './share.svelte';
import { canTrash } from './trash.svelte';
import { backup, canBackup } from './backup.svelte';
import { canFindDupes, findDupes } from './dupes.svelte';
import { install, installApp } from './install.svelte';
import { isPinned, togglePin, pins } from './pins.svelte';
import * as api from './api';
import { app, go, refresh, identityChanged, loadInfo } from './state.svelte';
import { openMenu, toast, toasts, dismiss, preview, player, signin, nameDlg, moveDlg, picsDlg, settings, trash, type MenuItem } from './layers.svelte';
import { enqueue } from './upload.svelte';
import { playSong, addable, addToList, stopPlayer } from './playing.svelte';
import { copyText, download } from './clipboard';
import type { Component } from 'svelte';
import { kind, typeNames, sizeText } from './format';

const absUrl = (path: string, dir: boolean) => location.origin + (dir ? api.dirUrl(path) : api.fileUrl(path));
const roWhy = () => app.writeWhy ?? undefined;
const whyMove = () => app.why('move', 'move', 'move or rename', 'Moving and renaming') ?? undefined;
const whyDelete = () => app.why('delete', 'delete', 'delete', 'Deleting') ?? undefined;

/** A write action was tried where it can't run: say why, and offer sign-in when that could help. */
export function readOnlyToast(what: string, why = app.writeWhy) {
  const offerSignIn = !!app.info?.accounts && !app.user && !app.perms.write;
  toast(`${why}, so ${what}.`, {
    icon: Lock,
    kind: 'warn',
    action: offerSignIn ? { label: 'Sign in', run: () => openSignIn() } : undefined,
  });
}

// ----- upload / new folder -----
let picker: HTMLInputElement | null = null;
export function pickFiles() {
  if (app.readOnly) return readOnlyToast('nothing can be uploaded here');
  picker ??= Object.assign(document.createElement('input'), { type: 'file', multiple: true });
  picker.onchange = () => {
    const files = [...(picker!.files ?? [])];
    picker!.value = '';
    if (files.length) enqueue(files, app.path);
  };
  picker.click();
}
export function startNewFolder() {
  if (app.readOnly) return readOnlyToast('you can’t make folders here');
  Object.assign(nameDlg, {
    open: true, title: 'New folder', icon: FolderPlus, value: '', ok: 'Create',
    run: async (name: string) => {
      await api.post('/api/mkdir', { dir: app.path, name });
      // Where you can't see folders, open the new one: otherwise it would seem that nothing happened.
      if (app.uploadOnly) await go(api.join(app.path, name));
      else await refresh(name, true);
    },
  });
}

const paths = () => app.targets().map((x) => api.join(app.path, x.name));

export function tryRename() {
  const why = whyMove();
  if (why) return readOnlyToast('names can’t be changed', why);
  const t = app.targets();
  if (t.length !== 1) return toast('Pick one item to rename.', { icon: Pencil });
  const it = t[0];
  Object.assign(nameDlg, {
    open: true, title: `Rename ${it.kind === 'dir' ? 'folder' : 'file'}`, icon: Pencil, value: it.name, ok: 'Rename',
    run: async (name: string) => {
      const r = await api.post<{ name: string }>('/api/rename', { path: api.join(app.path, it.name), name });
      await refresh(r.name, true);
    },
  });
}

export function tryMove() {
  const why = whyMove();
  if (why) return readOnlyToast('nothing can be moved', why);
  const p = paths();
  if (!p.length) return;
  Object.assign(moveDlg, { paths: p, copy: false, open: true });
}

/** Why these can't be copied, or undefined. The folder they go to is chosen next. */
function whyCopy(): string | undefined {
  if (api.shareId || !app.info?.features.includes('copy')) return 'Copying isn’t possible here';
  if (app.virtual) return 'This folder only holds volumes. Open one first';
  if (!app.perms.read) return `Your account can’t read files in ${app.volName}`;
  if (!app.info.volumes.some((v) => v.perms.write)) return app.user ? 'Your account can’t add files anywhere' : 'Visitors can’t add files anywhere';
}
export function tryCopy() {
  const why = whyCopy();
  if (why) return readOnlyToast('nothing can be copied', why);
  const p = paths();
  if (p.length) Object.assign(moveDlg, { paths: p, copy: true, open: true });
}

interface JobDone { names: string[]; sizes?: [number, number]; skipped?: number; failed?: number }
type MoveReply = JobDone | { job: string; done: number; total: number };

interface Trip { copy: boolean; from: string[]; to: string; what: string; where: string; undo: boolean }
/** `undo`: offer to take a move back (for drags, which slip). */
export async function moveTo(from: string[], to: string, { copy = false, undo = false } = {}) {
  const t: Trip = { copy, from, to, undo, what: from.length === 1 ? from[0].split('/').pop()! : `${from.length} items`, where: to.split('/').pop() || app.rootName };
  const r = await api.post<MoveReply>(copy ? '/api/copy' : '/api/move', { paths: from, to });
  if ('job' in r) void watchMove(r, t);
  else await moved(t, r.names);
}

async function moved({ copy, from, to, undo, what, where }: Trip, names: string[]) {
  await refresh(undefined, false);
  const home = api.parent(from[0]);
  const back = async () => {
    await api.post('/api/move', { paths: names.map((n) => api.join(to, n)), to: home }).then(
      () => toast(`Moved ${what} back`, { icon: FolderInput, kind: 'ok' }),
      (e) => toast(`Couldn’t move ${what} back. ${(e as Error).message}`, { icon: FolderInput, kind: 'warn' }),
    );
    await refresh(undefined, false);
  };
  toast(`${copy ? 'Copied' : 'Moved'} ${what} to ${where}`, {
    icon: copy ? CopyIcon : FolderInput, kind: 'ok',
    ...(undo && !copy ? { ms: 8000, action: { label: 'Undo', kbd: 'Ctrl Z', run: () => void back() } } : to !== app.path ? { action: { label: 'Open', run: () => void go(to) } } : {}),
  });
}

/** A copy, or a move to another disk, can take minutes. */
async function watchMove(r: MoveReply, t: Trip) {
  const { copy, what, where } = t;
  await watch(r, { icon: FolderInput, doing: `${copy ? 'Copying' : 'Moving'} ${what} to ${where}`, failed: `Couldn’t ${copy ? 'copy' : 'move'} ${what}.`, lost: `The server was restarted during the ${copy ? 'copy' : 'move'}. Check both folders.` }, (r) => moved(t, r.names));
}

interface Words { icon: Component<any>; doing: string; failed: string; lost: string }
/** Show how far a job on the server is, until it says it is done. */
async function watch(r: MoveReply, w: Words, done: (r: JobDone) => Promise<void>) {
  const text = () => `${w.doing}: ${'job' in r && r.total ? Math.min(99, Math.floor((r.done / r.total) * 100)) : 0}%`;
  const id = 'job' in r ? toast(text(), { icon: w.icon, progress: 0 }) : 0;
  try {
    while ('job' in r) {
      const bar = toasts.find((x) => x.id === id);
      if (bar) Object.assign(bar, { msg: text(), progress: r.total ? r.done / r.total : 0 });
      await new Promise((ok) => setTimeout(ok, 1000));
      const url: string = `/api/move/${r.job}`;
      // Connection lost: the server carries on, so keep asking.
      r = await api.json<MoveReply>(url).catch((e: api.ApiError) => {
        if (e.offline) return r;
        throw e;
      });
    }
    dismiss(id);
    await done(r);
  } catch (e) {
    dismiss(id);
    fail(e, w);
    await refresh(undefined, false);
  }
}
function fail(e: unknown, w: Words) {
  const err = e as api.ApiError;
  toast(`${w.failed} ${err.status === 404 && err.code === 'not_found' ? w.lost : err.message}`, { icon: w.icon, kind: 'warn', ms: 12000 });
}

// ----- zip and unzip on the server -----
const canPack = () => !api.shareId && !!app.info?.features.includes('pack');
/** Both write their result beside the original. */
function whyPack(): string | undefined {
  if (!canPack()) return 'Zipping isn’t possible here';
  if (app.virtual) return 'This folder only holds volumes. Open one first';
  if (!app.perms.read) return `Your account can’t read files in ${app.volName}`;
  return app.writeWhy ?? undefined;
}
export const isPlainZip = (name: string) => /\.(zip|cbz)$/i.test(name);

/** The new thing: in view if its folder is still open, else one click away. */
async function landed(dir: string, name: string, folder: boolean, msg: string, note = '') {
  const here = app.path === dir;
  if (here) await refresh(name, true);
  void loadInfo();
  toast(msg + note, {
    icon: FileArchive, kind: 'ok', ms: note ? 10000 : 6000,
    ...(folder || !here ? { action: { label: folder ? 'Open' : 'Show', run: () => void (folder ? go(api.join(dir, name)) : go(dir, { focus: name })) } } : {}),
  });
}

export async function tryPack() {
  const why = whyPack();
  if (why) return readOnlyToast('nothing was zipped', why);
  const dir = app.path;
  const names = app.targets().map((x) => x.name);
  if (!names.length) return;
  const what = names.length === 1 ? names[0] : `${names.length} items`;
  const w = { icon: FileArchive, doing: `Zipping ${what}`, failed: `Couldn’t zip ${what}.`, lost: 'The server was restarted, so it stopped. Try again.' };
  try {
    await watch(await api.post<MoveReply>('/api/pack', { dir, names }), w, async (r) => {
      const [from, to] = r.sizes ?? [0, 0];
      const small = to < from * 0.95;
      await landed(dir, r.names[0], false, `Made ${r.names[0]}: ${sizeText(to)}${small ? `, was ${sizeText(from)}` : ''}`, !small && from > 1e6 ? '. These files were already compressed, so it saves no space.' : '');
    });
  } catch (e) {
    fail(e, w);
  }
}

export async function tryUnzip(name?: string) {
  const why = whyPack();
  if (why) return readOnlyToast('nothing was unzipped', why);
  const dir = app.path;
  name ??= app.targets()[0]?.name;
  if (!name) return;
  const w = { icon: FileArchive, doing: `Unzipping ${name}`, failed: `Couldn’t unzip ${name}.`, lost: 'The server was restarted, so it stopped. Try again.' };
  try {
    await watch(await api.post<MoveReply>('/api/unzip', { path: api.join(dir, name) }), w, async (r) => {
      const n = r.skipped ?? 0;
      await landed(dir, r.names[0], true, `Unzipped into ${r.names[0]}`, n ? `. ${n === 1 ? '1 item was' : `${n} items were`} left out: hidden files, links, or names that can’t be used here.` : '');
    });
  } catch (e) {
    fail(e, w);
  }
}
// ----- smaller pictures -----
export type PicSize = 'small' | 'medium' | 'large' | 'same';
const ODD = /\.(heic|heif|avif|tiff?|bmp)$/i;
const canShrink = (name: string) => (/\.(jpe?g|jfif|png|webp|tiff?|bmp)$/i.test(name) || (/\.(heic|heif|avif)$/i.test(name) && !!app.info?.features.includes('thumbs-video')));
/** The picked items that are pictures we can make a smaller copy of. */
const pictures = () => (app.info?.features.includes('pictures') && !api.shareId ? app.targets().filter((x) => x.kind === 'file' && canShrink(x.name)).map((x) => x.name) : []);
export function openPictures() {
  const names = pictures();
  if (names.length) Object.assign(picsDlg, { names, convert: names.every((n) => ODD.test(n)), open: true });
}
export async function makePictures(names: string[], size: PicSize, place: boolean) {
  const dir = app.path;
  const what = names.length === 1 ? names[0] : `${names.length} pictures`;
  const w = { icon: ImageDown, doing: `Making ${what} smaller`, failed: `No copy of ${what} was made.`, lost: 'The server was restarted, so it stopped. The copies made so far are there.' };
  try {
    await watch(await api.post<MoveReply>('/api/pictures', { dir, names, size, place }), w, async (r) => {
      const [from, to] = r.sizes ?? [0, 0];
      const one = r.names.length === 1;
      const sizes = to < from ? `${sizeText(to)}, was ${sizeText(from)}` : sizeText(to);
      const rest = [
        r.skipped ? `${r.skipped} ${r.skipped === 1 ? 'was' : 'were'} small already` : '',
        r.failed ? `${r.failed} couldn’t be read` : '',
      ].filter(Boolean).join(', ');
      if (app.path === dir) {
        await refresh(r.names[0], true);
        // Picked, so the next step (share, zip, move) is one key away.
        if (!one) for (const n of r.names) app.sel.add(n);
      }
      void loadInfo();
      toast(`Made ${one ? r.names[0] : `${r.names.length} copies`}: ${sizes}${rest ? `. ${rest}.` : ''}`, {
        icon: ImageDown, kind: r.failed ? 'warn' : 'ok', ms: rest ? 10000 : 6000,
        ...(app.path === dir ? {} : { action: { label: 'Show', run: () => void go(dir, { focus: r.names[0] }) } }),
      });
    });
  } catch (e) {
    fail(e, w);
  }
}

/** Z: a zip is unpacked, anything else is zipped. */
export function zipKey() {
  const t = app.targets();
  if (t.length === 1 && t[0].kind === 'file' && isPlainZip(t[0].name)) void tryUnzip();
  else void tryPack();
}

export async function tryDelete() {
  const why = whyDelete();
  if (why) return readOnlyToast('nothing was deleted', why);
  const p = paths();
  if (!p.length) return;
  const dir = app.path;
  const keep = app.cur;
  try {
    const r = await api.post<{ ids: string[] }>('/api/delete', { paths: p });
    await refresh(undefined, false);
    app.selectOnly(Math.min(keep, app.items.length - 1));
    toast(`Moved ${p.length === 1 ? p[0].split('/').pop() : `${p.length} items`} to trash`, {
      icon: Trash2, ms: 8000,
      action: {
        label: 'Undo', kbd: 'Ctrl Z',
        run: async () => {
          await api.post('/api/restore', { dir, ids: r.ids });
          if (app.path === dir) await refresh(p[0].split('/').pop(), true);
          toast('Restored', { icon: Trash2, kind: 'ok' });
        },
      },
    });
  } catch (e) {
    toast((e as Error).message, { icon: Trash2, kind: 'warn' });
  }
}

export function openSignIn(reason = '') {
  signin.reason = reason;
  signin.open = true;
}

export async function signOut() {
  const who = app.user;
  try {
    await api.logout();
  } catch {
    return toast('Couldn’t sign out: the server can’t be reached.', { icon: LogOut, kind: 'warn' });
  }
  stopPlayer();
  await identityChanged();
  toast(who ? `Signed out of ${who}` : 'Signed out', { icon: LogOut, kind: 'ok' });
}

export async function signedIn() {
  await identityChanged();
  toast(`Signed in as ${app.user}`, { icon: LogIn, kind: 'ok' });
}

export function openPreview(i: number) {
  const it = app.items[i];
  if (!it || it.kind === 'dir') return;
  if (kind(it) === 'audio') return playFrom(i);
  app.selectOnly(i);
  preview.name = it.name;
}

export function playFrom(i: number) {
  playSong(app.items[i]);
}

/** One file downloads as itself; a folder or several items as one zip, streamed by the server. */
export function downloadTargets() {
  const t = app.targets();
  if (!t.length) return downloadFolder();
  if (t.length === 1 && t[0].kind === 'file') return download(api.fileUrl(api.join(app.path, t[0].name)));
  if (!app.perms.read) return toast('This folder is link-only: open files by their link.', { icon: Download, kind: 'warn' });
  download(api.zipUrl(app.path, t.map((x) => x.name)));
  toast(`Zipping ${t.length === 1 ? t[0].name : `${t.length} items`}. The download starts right away.`, { icon: Download });
}

/** The big button on a share page: everything, or only the files a filter shows. */
export function downloadShown() {
  if (!app.filter.size) return downloadFolder();
  app.sel.clear();
  app.selectAll();
  downloadTargets();
}

export function downloadFolder() {
  if (!app.perms.read || app.virtual) return toast('This folder can’t be downloaded as a zip.', { icon: Download, kind: 'warn' });
  download(api.zipUrl(app.path, []));
  toast(`Zipping ${app.path.split('/').pop() || app.rootName}. The download starts right away.`, { icon: Download });
}

export async function copyLinks() {
  const t = app.targets();
  const links = (t.length ? t : [{ name: '', kind: 'dir' as const }]).map((x) =>
    absUrl(api.join(app.path, x.name), x.kind === 'dir'),
  );
  const ok = await copyText(links.join('\n'));
  if (ok) toast(links.length === 1 ? 'Link copied' : `${links.length} links copied`, { icon: Link, kind: 'ok' });
  else toast('Couldn’t copy. Your browser blocked the clipboard.', { icon: Link, kind: 'warn' });
}

export function toggleRail() {
  app.rail = app.rail === 'full' ? 'mini' : 'full';
  app.savePrefs();
}

/** Signed in, on the normal app (not a share page), and the server can share. */
export const canShare = () => !!app.user && !api.shareId && !!app.info?.features.includes('share');

/** S: share the item under the cursor (or the selection's first item). */
export function shareKey() {
  if (!canShare()) return;
  const it = app.targets()[0];
  if (it) openShare(api.join(app.path, it.name), it.name, it.kind === 'dir');
  else shareHere();
}
export function shareHere() {
  if (canShare() && !app.virtual && app.perms.read) openShare(app.path, app.path.split('/').pop() || app.rootName, true);
}

/** P: pin the folder under the cursor, or the open folder when the cursor is on a file. */
export function pinKey() {
  if (api.shareId) return;
  const it = app.items[app.cur];
  if (it?.kind === 'dir') return togglePin(api.join(app.path, it.name), it.name);
  if (app.path && !app.virtual) togglePin(app.path, app.path.split('/').pop()!);
}

export function toggleDetails() {
  app.details = !app.details;
  app.savePrefs();
}

export function toggleLayout() {
  app.layout = app.layout === 'flat' ? 'islands' : 'flat';
  app.savePrefs();
}

export function toggleView() {
  app.view = app.view === 'list' ? 'grid' : 'list';
  app.savePrefs();
}

/** Phones: what the sidebar holds on wide screens. */
export function phoneMenu(x: number, y: number, fromKey = false) {
  const ro = app.readOnly;
  const vols = app.info?.volumes ?? [];
  openMenu(
    [
      ...(vols.length > 1 ? vols.map((v): MenuItem => ({ label: v.name, icon: HardDrive, on: app.volume?.url === v.url, run: () => void go(v.url) })) : []),
      ...(vols.length > 1 ? [{ sep: true }] : []),
      ...pins.list.map((p): MenuItem => ({ label: p.name, icon: Pin, run: () => void go(p.path) })),
      ...(pins.list.length ? [{ sep: true }] : []),
      { label: 'New folder', icon: FolderPlus, disabled: ro, why: ro ? roWhy() : undefined, run: startNewFolder },
      ...(canBackup() ? [{ label: 'Back up photos', icon: ImageUp, run: () => (backup.open = true) }] : []),
      ...(canFindDupes() ? [{ label: 'Find duplicates', icon: Files, run: () => findDupes() }] : []),
      ...(app.user ? [{ label: 'Your shared links', icon: Link2, run: () => void openShares() }] : []),
      ...(canTrash() ? [{ label: 'Trash', icon: Trash2, run: () => (trash.open = true) }] : []),
      { label: 'Settings', icon: Settings, run: () => (settings.open = true) },
      ...(install.how !== 'none' && install.how !== 'insecure' ? [{ label: 'Install as an app', icon: MonitorSmartphone, run: () => void installApp() }] : []),
      ...(app.info?.accounts ? [app.user ? { label: `Sign out of ${app.user}`, icon: LogOut, run: () => void signOut() } : { label: 'Sign in', icon: LogIn, run: () => openSignIn() }] : []),
    ],
    x, y, { fromKey },
  );
}

/** T, or the funnel on the Type heading: tick the types to show. Opens under whichever filter control is on screen. */
export function filterMenu(at?: HTMLElement, fromKey = true) {
  if (app.stale) return;
  if (app.types.length < 2) return toast(app.types.length ? 'Every file here is the same type.' : 'There are no files here to filter.', { icon: ListFilter });
  at ??= [...document.querySelectorAll<HTMLElement>('[data-typefilter]')].find((x) => x.offsetParent) ?? document.querySelector<HTMLElement>('.rows')!;
  const r = at.getBoundingClientRect();
  const y = at.matches('.rows') ? r.top + 8 : r.bottom + 4;
  openMenu(
    [
      { label: 'All files', note: String(app.fileCount), check: () => !app.filter.size, run: () => app.setFilter([]) },
      { sep: true },
      ...app.types.map(([t, n]): MenuItem => ({ label: typeNames(t), note: String(n), check: () => app.filter.has(t), run: () => app.toggleType(t) })),
    ],
    r.left, y, { fromKey, flipY: r.top - 4, focusAfter: document.querySelector<HTMLElement>('.rows') },
  );
}

/** Right-click or ⋯ on items. Disabled entries say why. */
export function itemMenu(x: number, y: number, opts: Parameters<typeof openMenu>[3] = {}) {
  const t = app.targets();
  if (!t.length) return;
  const one = t.length === 1 ? t[0] : null;
  const mv = whyMove();
  const del = whyDelete();
  const items: MenuItem[] = [];
  if (one?.kind === 'dir') items.push({ label: 'Open', icon: FolderOpen, kbd: 'Enter', run: () => go(api.join(app.path, one.name)) });
  if (one?.kind === 'file') items.push({ label: kind(one) === 'audio' ? 'Play' : 'Preview', icon: kind(one) === 'audio' ? Play : Eye, kbd: 'Space', run: () => openPreview(app.items.indexOf(one)) });
  if (player.track && addable(t).length) items.push({ label: 'Add to playing list', icon: ListPlus, run: () => addToList(t) });
  items.push({ label: one?.kind === 'file' ? 'Download' : 'Download as zip', icon: Download, kbd: 'D', run: downloadTargets });
  items.push({ label: one ? 'Copy link' : `Copy ${t.length} links`, icon: Link, kbd: 'Ctrl C', run: copyLinks });
  items.push({ label: 'Details', icon: Info, kbd: 'I', run: () => { app.details = true; app.savePrefs(); } });
  if (one && canShare()) items.push({ label: 'Share…', icon: Share2, kbd: 'S', run: () => openShare(api.join(app.path, one.name), one.name, one.kind === 'dir') });
  if (one?.kind === 'dir' && !api.shareId) {
    const p = api.join(app.path, one.name);
    items.push({ label: isPinned(p) ? 'Unpin from sidebar' : 'Pin to sidebar', icon: isPinned(p) ? PinOff : Pin, kbd: 'P', run: () => togglePin(p, one.name) });
  }
  items.push({ sep: true });
  if (one) items.push({ label: 'Rename', icon: Pencil, kbd: 'F2', disabled: !!mv, why: mv, run: tryRename });
  if (canPack()) {
    const zp = whyPack();
    if (one?.kind === 'file' && isPlainZip(one.name)) items.push({ label: 'Unzip here', icon: PackageOpen, kbd: 'Z', disabled: !!zp, why: zp, run: () => void tryUnzip() });
    else items.push({ label: 'Compress to zip', icon: FileArchive, kbd: 'Z', disabled: !!zp, why: zp, run: () => void tryPack() });
  }
  if (pictures().length) {
    const pp = whyPack();
    const odd = pictures().every((n) => ODD.test(n));
    items.push({ label: odd ? 'Convert to JPG…' : one ? 'Make smaller…' : 'Make pictures smaller…', icon: ImageDown, disabled: !!pp, why: pp, run: openPictures });
  }
  const cp = whyCopy();
  items.push({ label: 'Copy to…', icon: CopyIcon, kbd: 'C', disabled: !!cp, why: cp, run: tryCopy });
  items.push({ label: 'Move to…', icon: FolderInput, kbd: 'M', disabled: !!mv, why: mv, run: tryMove });
  items.push({ label: 'Move to trash', icon: Trash2, kbd: 'Del', danger: !del, disabled: !!del, why: del, run: () => void tryDelete() });
  openMenu(items, x, y, opts);
}

/** Right-click on empty space. */
export function bgMenu(x: number, y: number) {
  const ro = app.readOnly;
  openMenu(
    [
      { label: 'Upload files…', icon: Upload, kbd: 'U', disabled: ro, why: ro ? roWhy() : undefined, run: pickFiles },
      { label: 'New folder', icon: FolderPlus, kbd: 'N', disabled: ro, why: ro ? roWhy() : undefined, run: startNewFolder },
      { sep: true },
      { label: app.view === 'list' ? 'Show as grid' : 'Show as list', icon: app.view === 'list' ? LayoutGrid : List, kbd: 'G', run: toggleView },
      { label: 'Refresh', icon: RefreshCw, kbd: 'R', run: () => refresh() },
      { label: 'Copy link to this folder', icon: Link, run: () => { app.sel.clear(); copyLinks(); } },
      ...(canFindDupes() && !app.virtual && app.perms.read ? [{ label: 'Find duplicates…', icon: Files, run: () => findDupes(app.path) }] : []),
      { label: 'Download folder as zip', icon: FileArchive, disabled: !app.perms.read || app.virtual, run: downloadFolder },
      ...(canShare() && !app.virtual && app.perms.read ? [{ label: 'Share this folder…', icon: Share2, run: shareHere }] : []),
      ...(app.path && !app.virtual && !api.shareId
        ? [{ label: isPinned(app.path) ? 'Unpin this folder' : 'Pin this folder', icon: isPinned(app.path) ? PinOff : Pin, run: () => togglePin(app.path, app.path.split('/').pop()!) }]
        : []),
    ],
    x,
    y,
  );
}
