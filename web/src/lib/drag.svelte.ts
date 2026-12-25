// Dragging files and folders inside the app. Onto a folder or the path: move them there (Ctrl: copy). To another volume
// it copies unless Shift is held, like between drives in a file manager. A single folder can also go to the sidebar as a pin.
import { app } from './state.svelte';
import { dirUrl, fileUrl, join, parent } from './api';
import { dragged } from './pins.svelte';
import { moveTo } from './actions';
import { toast } from './layers.svelte';
import { FolderInput } from '@lucide/svelte';

export const drag = $state({
  /** What is on its way. */
  paths: [] as string[],
  /** The folder under the pointer, if it can take them. */
  over: null as string | null,
  copy: false,
});
let badge: HTMLElement | null = null;

const volOf = (p: string) => {
  let best = null as (typeof app)['volume'];
  for (const v of app.info?.volumes ?? []) if ((v.url === '' || p === v.url || p.startsWith(v.url + '/')) && (!best || v.url.length > best.url.length)) best = v;
  return best;
};

export function dragStart(e: DragEvent, i: number) {
  const it = app.items[i];
  if (!app.sel.has(it.name)) app.selectOnly(i);
  const many = app.targets();
  drag.paths = many.map((x) => join(app.path, x.name));
  const dt = e.dataTransfer!;
  dt.effectAllowed = 'all';
  // Outside the app it carries links.
  const urls = many.map((x) => location.origin + (x.kind === 'dir' ? dirUrl : fileUrl)(join(app.path, x.name)));
  dt.setData('text/uri-list', urls.join('\r\n'));
  dt.setData('text/plain', urls.join('\n'));
  if (many.length === 1 && it.kind === 'dir') dragged.item = { path: drag.paths[0], name: it.name };
  badge = document.createElement('div');
  badge.className = 'drag-badge card';
  badge.textContent = many.length === 1 ? it.name : `${many.length} items`;
  document.body.append(badge);
  dt.setDragImage(badge, -14, -10);
}
export function dragEnd() {
  drag.paths = [];
  drag.over = null;
  dragged.item = null;
  badge?.remove();
  badge = null;
}

/** Can what is dragged go into `to`, and how? */
function plan(e: DragEvent, to: string): 'move' | 'copy' | null {
  if (!drag.paths.length || !volOf(to)?.perms.write) return null;
  if (drag.paths.some((p) => to === p || to.startsWith(p + '/'))) return null;
  const same = volOf(drag.paths[0])?.url === volOf(to)?.url;
  const copy = e.ctrlKey || e.metaKey || (!same && !e.shiftKey) || !app.perms.move;
  if (copy) return app.info?.features.includes('copy') && app.perms.read ? 'copy' : null;
  return parent(drag.paths[0]) === to ? null : 'move';
}
export function dragOver(e: DragEvent, to: string | null) {
  if (!drag.paths.length) return;
  const how = to === null ? null : plan(e, to);
  drag.over = how ? to : null;
  if (!how) return;
  e.preventDefault();
  drag.copy = how === 'copy';
  e.dataTransfer!.dropEffect = how;
}
export async function dropOn(e: DragEvent, to: string | null) {
  if (!drag.paths.length || to === null) return;
  const how = plan(e, to);
  const from = [...drag.paths];
  dragEnd();
  if (!how) return;
  e.preventDefault();
  e.stopPropagation();
  try {
    await moveTo(from, to, { copy: how === 'copy', undo: true });
  } catch (err) {
    toast((err as Error).message, { icon: FolderInput, kind: 'warn' });
  }
}
