// What the user can do to items. Menus, keys and buttons all call these, so every path behaves the same.
import { Eye, Play, FolderOpen, Download, Link, Pencil, FolderInput, Trash2, Upload, FolderPlus, LayoutGrid, List, RefreshCw, Lock, LogIn, LogOut } from '@lucide/svelte';
import * as api from './api';
import { app, go, refresh, identityChanged } from './state.svelte';
import { openMenu, toast, preview, player, signin, newFolder, type MenuItem } from './layers.svelte';
import { enqueue } from './upload.svelte';
import { copyText, download } from './clipboard';
import { kind } from './format';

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
  newFolder.open = true;
}
export function tryDelete() {
  readOnlyToast('nothing was deleted', whyDelete() ?? 'Deleting arrives in a later version');
}
export function tryRename() {
  readOnlyToast('names can’t be changed', whyMove() ?? 'Renaming arrives in a later version');
}
export function tryMove() {
  readOnlyToast('nothing can be moved', whyMove() ?? 'Moving arrives in a later version');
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
  await identityChanged();
  toast(who ? `Signed out of ${who}` : 'Signed out', { icon: LogOut, kind: 'ok' });
}

export async function signedIn() {
  await identityChanged();
  toast(`Signed in as ${app.user}`, { icon: LogIn, kind: 'ok' });
}

export function openPreview(i: number, from?: DOMRect) {
  const it = app.items[i];
  if (!it || it.kind === 'dir') return;
  if (kind(it) === 'audio') return playFrom(i);
  app.selectOnly(i);
  preview.originX = from ? from.left + 48 : innerWidth / 2;
  preview.originY = from ? from.top + from.height / 2 : innerHeight / 2;
  preview.index = i;
}

export function playFrom(i: number) {
  const audio = app.items.filter((x) => kind(x) === 'audio');
  player.queue = audio.map((x) => ({ path: api.join(app.path, x.name), name: x.name }));
  const it = app.items[i];
  player.track = { path: api.join(app.path, it.name), name: it.name };
}

export function downloadTargets() {
  const files = app.targets().filter((x) => x.kind === 'file');
  if (!files.length) return toast('Folders download as zip in a later version. Pick a file for now.', { icon: Download });
  if (files.length > 1) return toast('Several files download as one zip in a later version. Pick one file for now.', { icon: Download });
  download(api.fileUrl(api.join(app.path, files[0].name)));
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

export function toggleLayout() {
  app.layout = app.layout === 'flat' ? 'islands' : 'flat';
  app.savePrefs();
}

export function toggleView() {
  app.view = app.view === 'list' ? 'grid' : 'list';
  app.savePrefs();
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
  if (one?.kind === 'file') {
    items.push({ label: kind(one) === 'audio' ? 'Play' : 'Preview', icon: kind(one) === 'audio' ? Play : Eye, kbd: 'Space', run: () => openPreview(app.items.indexOf(one)) });
    items.push({ label: 'Download', icon: Download, kbd: 'D', run: downloadTargets });
  }
  items.push({ label: one ? 'Copy link' : `Copy ${t.length} links`, icon: Link, kbd: 'Ctrl C', run: copyLinks });
  items.push({ sep: true });
  if (one) items.push({ label: 'Rename', icon: Pencil, kbd: 'F2', disabled: !!mv, why: mv });
  items.push({ label: 'Move to…', icon: FolderInput, kbd: 'M', disabled: !!mv, why: mv });
  items.push({ label: 'Move to trash', icon: Trash2, kbd: 'Del', danger: !del, disabled: !!del, why: del });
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
    ],
    x,
    y,
  );
}
