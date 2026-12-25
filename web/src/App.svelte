<script lang="ts">
  import { onMount } from 'svelte';
  import { Lock } from '@lucide/svelte';
  import { app, go, up, refresh, loadInfo } from './lib/state.svelte';
  import { menu, palette, preview, signin, nameDlg, moveDlg, picsDlg, driveHelp, settings, trash } from './lib/layers.svelte';
  import { pathFromLocation, join } from './lib/api';
  import { itemMenu, openPreview, downloadTargets, copyLinks, toggleView, toggleRail, toggleDetails, pinKey, shareKey, readOnlyToast, pickFiles, startNewFolder, tryDelete, tryRename, tryMove, tryCopy, filterMenu, zipKey } from './lib/actions';
  import { enqueue, enqueueEntries, onUploaded, uploads } from './lib/upload.svelte';
  import { toast, toasts, dismiss } from './lib/layers.svelte';
  import { CircleCheck, Upload as UploadIcon } from '@lucide/svelte';
  import { fade } from './lib/motion';
  import Rail from './components/Rail.svelte';
  import Header from './components/Header.svelte';
  import FileList from './components/FileList.svelte';
  import StatusBar from './components/StatusBar.svelte';
  import ContextMenu from './components/ContextMenu.svelte';
  import Tooltip from './components/Tooltip.svelte';
  import Toasts from './components/Toasts.svelte';
  import Viewer from './viewer/Viewer.svelte';
  import Palette from './components/Palette.svelte';
  import Player from './components/Player.svelte';
  import SignIn from './components/SignIn.svelte';
  import NameDialog from './components/NameDialog.svelte';
  import MoveDialog from './components/MoveDialog.svelte';
  import Backup from './components/Backup.svelte';
  import { backup } from './lib/backup.svelte';
  import Duplicates from './components/Duplicates.svelte';
  import { dupes } from './lib/dupes.svelte';
  import PicturesDialog from './components/PicturesDialog.svelte';
  import Details from './components/Details.svelte';
  import ShareDialog from './components/ShareDialog.svelte';
  import DriveHelp from './components/DriveHelp.svelte';
  import Settings from './components/Settings.svelte';
  import DiskNotice from './components/DiskNotice.svelte';
  import { themes, loadThemes, applyTheme } from './lib/themes.svelte';
  import ShareGate from './components/ShareGate.svelte';
  import { shareId } from './lib/api';
  import Trash from './components/Trash.svelte';
  import { bar } from './viewer/bar.svelte';
  import { visit, shareDlg } from './lib/share.svelte';
  import UploadTray from './components/UploadTray.svelte';

  let list = $state<ReturnType<typeof FileList>>();

  // ----- theme: system / light / dark -----
  const sysLight = matchMedia('(prefers-color-scheme: light)');
  let sys = $state(sysLight.matches ? 'light' : 'dark');
  // A user theme is applied once /api/themes answers; until then its base (or black metal) shows.
  $effect(() => {
    void themes.user;
    applyTheme(app.theme, sys as 'dark' | 'light');
  });
  void loadThemes();
  // Focus rings only for keyboard users (body class, read by CSS everywhere).
  $effect(() => {
    document.body.classList.toggle('kb', app.kb);
  });
  // The tab title follows the folder; the volume name arrives a moment after the first listing.
  $effect(() => {
    const name = app.path.split('/').pop() || (app.info ? app.rootName : '');
    document.title = name ? `${name} | rs-copyparty` : 'rs-copyparty';
  });

  // After a navigation started from a button that goes away or loses meaning (breadcrumb, empty-state
  // button, rail), put focus on the list so the keyboard keeps working.
  $effect(() => {
    void app.path;
    queueMicrotask(() => {
      const a = document.activeElement;
      if (!a || a === document.body || a.closest('.crumbs, .empty, .rail')) list?.focus();
    });
  });


  // ----- keyboard users get focus rings; the next pointer press hides them -----
  const NAV = ['Tab', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Home', 'End', 'PageUp', 'PageDown'];
  function anyKey(e: KeyboardEvent) {
    if (NAV.includes(e.key)) app.kb = true;
  }

  function cols() {
    if (app.view !== 'grid') return 1;
    const g = document.querySelector('.rows.grid');
    return g ? getComputedStyle(g).gridTemplateColumns.split(' ').length : 1;
  }
  function move(delta: number, extend: boolean) {
    if (!app.items.length) return;
    const n = Math.max(0, Math.min(app.items.length - 1, app.cur + delta));
    if (extend) app.range(n);
    else app.selectOnly(n);
  }
  const page = () => Math.max(1, Math.floor((document.querySelector('.rows')?.clientHeight ?? 400) / 36) - 1);

  function key(e: KeyboardEvent) {
    if (menu.open || palette.open || preview.name !== null || signin.open || nameDlg.open || moveDlg.open || picsDlg.open || dupes.open || backup.open || shareDlg.open || driveHelp.open || settings.open || trash.open) return; // those layers handle their own keys
    const t = e.target as HTMLElement;
    if (t.matches('input, textarea, select, [contenteditable]')) return;
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key;
    const lower = k.length === 1 ? k.toLowerCase() : k;
    if (mod && lower === 'k') { e.preventDefault(); palette.open = true; return; }
    if (mod && lower === 'a') { e.preventDefault(); app.selectAll(); return; }
    if (mod && lower === 'c') {
      if (window.getSelection()?.toString()) return; // the user is copying text: leave it alone
      e.preventDefault(); copyLinks(); return;
    }
    if (mod && lower === 'z') {
      // Undo the latest undoable action (its toast says so).
      const t = [...toasts].reverse().find((x) => x.action?.label === 'Undo');
      if (t) { e.preventDefault(); dismiss(t.id); t.action!.run(); }
      return;
    }
    if (mod || e.altKey) return;
    if (k === ',') { e.preventDefault(); settings.open = true; return; }
    // While a folder is loading, the rows on screen belong to the previous folder: don't act on them.
    if (app.stale && k !== 'Backspace' && k !== '/' && k !== 'Escape') { if (k.length === 1 || k.startsWith('Arrow') || k === 'Enter') e.preventDefault(); return; }
    // Plain keys act on the file list only when focus isn't on another control.
    if (t.closest('button, a, audio, video') && (k === 'Enter' || k === ' ')) return;
    const c = cols();
    switch (k) {
      case 'ArrowDown': case 'j': e.preventDefault(); return move(c, e.shiftKey);
      case 'ArrowUp': case 'k': e.preventDefault(); return move(-c, e.shiftKey);
      case 'ArrowRight': if (app.view === 'grid') { e.preventDefault(); move(1, e.shiftKey); } return;
      case 'ArrowLeft': if (app.view === 'grid') { e.preventDefault(); move(-1, e.shiftKey); } return;
      case 'PageDown': e.preventDefault(); return move(page() * c, e.shiftKey);
      case 'PageUp': e.preventDefault(); return move(-page() * c, e.shiftKey);
      case 'Home': e.preventDefault(); return move(-1e9, e.shiftKey);
      case 'End': e.preventDefault(); return move(1e9, e.shiftKey);
      case 'Enter': {
        e.preventDefault();
        const it = app.items[app.cur];
        if (!it) return;
        if (it.kind === 'dir') return void go(join(app.path, it.name));
        return openPreview(app.cur);
      }
      case ' ': {
        e.preventDefault();
        const it = app.items[app.cur];
        if (it?.kind === 'dir') return void go(join(app.path, it.name));
        return openPreview(app.cur);
      }
      case 'Backspace': e.preventDefault(); return up();
      case 'Escape': if (app.sel.size) app.sel.clear(); else if (app.filter.size) app.setFilter([]); return;
      case '/': e.preventDefault(); palette.open = true; return;
      case 'Delete': return void tryDelete();
      case 'F2': e.preventDefault(); return tryRename();
      case 'ContextMenu': break;
      default:
        switch (lower) {
          case 'g': return toggleView();
          case 't': e.preventDefault(); return void filterMenu();
          case '[': return toggleRail();
          case 'i': return toggleDetails();
          case 'p': return pinKey();
          case 's': e.preventDefault(); return shareKey();
          case 'd': return downloadTargets();
          case 'r': return void refresh();
          case 'u': return pickFiles();
          case 'n': e.preventDefault(); return startNewFolder();
          case 'm': e.preventDefault(); return tryMove();
          case 'c': e.preventDefault(); return tryCopy();
          case 'z': return zipKey();
        }
    }
    if (k === 'ContextMenu' || (e.shiftKey && k === 'F10')) {
      e.preventDefault();
      const r = list?.rowRect(app.cur);
      if (!r) return;
      if (!app.sel.has(app.items[app.cur].name)) app.selectOnly(app.cur);
      itemMenu(r.left + 40, r.bottom, { fromKey: true, flipY: r.top });
    }
  }

  let skipPop = false;
  function closePreview() {
    if (preview.name === null) return;
    preview.name = null;
    // Opening it added a history entry (so a phone's Back button closes it): take that away again.
    if (history.state?.viewer) {
      skipPop = true;
      history.back();
    }
    list?.focus();
  }

  // ----- drop files from the desktop -----
  let dragN = 0;
  let dropping = $state(false);
  const hasFiles = (e: DragEvent) => e.dataTransfer?.types.includes('Files');
  function dragenter(e: DragEvent) {
    if (!hasFiles(e)) return;
    e.preventDefault();
    if (dragN++ === 0) dropping = true;
  }
  function dragover(e: DragEvent) {
    if (!hasFiles(e)) return;
    e.preventDefault();
    e.dataTransfer!.dropEffect = app.readOnly ? 'none' : 'copy';
  }
  function dragleave() {
    if (--dragN <= 0) { dragN = 0; dropping = false; }
  }
  function drop(e: DragEvent) {
    if (!hasFiles(e)) return;
    e.preventDefault();
    dragN = 0;
    dropping = false;
    if (app.readOnly) return readOnlyToast('nothing was uploaded');
    // Entries must be taken now: the drop's data is gone once this handler returns.
    const entries = [...(e.dataTransfer?.items ?? [])].map((i) => i.webkitGetAsEntry?.()).filter((x): x is FileSystemEntry => !!x);
    if (!entries.some((x) => x.isDirectory)) {
      const files = [...(e.dataTransfer?.files ?? [])];
      if (files.length) enqueue(files, app.path);
      return;
    }
    const dir = app.path;
    void enqueueEntries(entries, dir).then(async (r) => {
      if (r.failed.length) toast(`Couldn’t make ${r.failed.length === 1 ? `the folder “${r.failed[0]}”` : `${r.failed.length} folders`}, so ${r.failed.length === 1 ? 'it was' : 'they were'} skipped.`, { icon: UploadIcon, kind: 'warn' });
      if (!r.files && r.folders) toast(`Made ${r.folders === 1 ? '1 empty folder' : `${r.folders} empty folders`}.`, { icon: UploadIcon, kind: 'ok' });
      if (app.path === dir) await refresh(undefined, false);
    });
  }

  // When a file lands in the folder on screen, show it; when all are done, say so once.
  let seenAt = 0;
  onUploaded((j) => {
    // Many files at once: reading the whole folder again after each would be slower than the upload.
    const many = uploads.jobs.length > 20 && uploads.jobs.some((x) => x.state === 'queued');
    if (j.dir === app.path && (!many || Date.now() - seenAt > 5000)) {
      seenAt = Date.now();
      void refresh(j.name);
    }
    if (!uploads.jobs.some((x) => x.state === 'queued' || x.state === 'hashing' || x.state === 'sending')) {
      const n = uploads.jobs.filter((x) => x.state === 'done').length;
      toast(n === 1 ? `Uploaded ${j.name}` : `${n} files uploaded`, { icon: CircleCheck, kind: 'ok' });
      void loadInfo(); // less free space now
    }
  });

  onMount(() => {
    sysLight.addEventListener('change', (e) => (sys = e.matches ? 'light' : 'dark'));
    const pop = () => {
      if (skipPop) return void (skipPop = false);
      if (preview.name !== null) {
        if (bar.view.hold) {
          // Back with unsaved text: stay, and ask.
          history.pushState({ viewer: true }, '');
          return bar.view.hold(closePreview);
        }
        preview.name = null;
        list?.focus();
        return;
      }
      void go(pathFromLocation(), { push: false });
    };
    addEventListener('popstate', pop);
    loadInfo();
    go(pathFromLocation(), { push: false }).then(() => list?.focus());
    // Refresh quietly when the tab comes back, so lists aren't stale after a while away.
    const vis = () => {
      if (document.visibilityState !== 'visible' || Date.now() - app.fetchedAt < 10_000) return;
      void refresh();
      void loadInfo();
    };
    document.addEventListener('visibilitychange', vis);
    return () => {
      removeEventListener('popstate', pop);
      document.removeEventListener('visibilitychange', vis);
    };
  });
</script>

<svelte:window onkeydown={key} onkeydowncapture={anyKey} onpointerdowncapture={() => (app.kb = false)}
  ondragenter={dragenter} ondragover={dragover} ondragleave={dragleave} ondrop={drop} />

{#if shareId && (visit.error || visit.info?.locked)}
  <ShareGate />
{:else}
<div class="app" class:mini={app.rail === 'mini'} class:islands={app.layout === 'islands'} class:shared={!!shareId}>
  {#if !shareId}<Rail />{/if}
  <main class="sheet">
    <Header />
    <DiskNotice />
    <div class="body">
      <div class="files"><FileList bind:this={list} /></div>
      {#if app.details}<Details />{/if}
    </div>
    <StatusBar />
  </main>
</div>
{/if}

<ContextMenu />
<Viewer onClose={closePreview} />
<Palette onClose={() => list?.focus()} />
<SignIn onClose={() => list?.focus()} />
<NameDialog onClose={() => list?.focus()} />
<MoveDialog onClose={() => list?.focus()} />
<PicturesDialog onClose={() => list?.focus()} />
<Duplicates onClose={() => list?.focus()} />
<Backup onClose={() => list?.focus()} />
<ShareDialog onClose={() => list?.focus()} />
<DriveHelp onClose={() => list?.focus()} />
<Settings onClose={() => list?.focus()} />
<Trash onClose={() => list?.focus()} />
<UploadTray />
<Player />
<Toasts />
<Tooltip />

{#if dropping}
  <div class="drop" class:ro={app.readOnly} in:fade out:fade={{ out: true }}>
    <div class="card">
      {#if app.readOnly}
        <Lock size={40} strokeWidth={1.25} />
        <h3>Can’t upload here</h3>
        <p>{app.writeWhy}.</p>
      {:else}
        <UploadIcon size={40} strokeWidth={1.25} />
        <h3>Drop to upload</h3>
        <p>Into {app.path.split('/').pop() || app.rootName}</p>
      {/if}
    </div>
  </div>
{/if}

<style>
  .app { display: grid; grid-template-columns: 240px minmax(0, 1fr); height: 100%; transition: grid-template-columns 160ms cubic-bezier(0.2, 0, 0, 1); }
  .app.mini { grid-template-columns: 56px minmax(0, 1fr); }
  .app.shared, .app.shared.mini { grid-template-columns: minmax(0, 1fr); }
  .app.shared.islands > .sheet { margin: 8px; }
  /* Islands: sidebar and files float as rounded cards on the background, with a gap between them. */
  /* Islands: the sidebar sits flat in the background; only the files view floats, up front, as a rounded card. */
  .app.islands { background: var(--bg); }
  .app.islands > :global(.rail) { border-right: 0; background: var(--bg); }
  .app.islands > .sheet { margin: 8px 8px 8px 0; border: 1px solid var(--line); border-radius: var(--r4); overflow: hidden; box-shadow: 0 8px 28px rgba(0, 0, 0, 0.28); }
  @media (prefers-reduced-motion: reduce) { .app { transition: none; } }
  .sheet { display: flex; flex-direction: column; min-height: 0; min-width: 0; background: var(--surface); }
  .body { flex: 1; display: flex; min-height: 0; }
  .files { container: files / inline-size; flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .files > :global(.rows) { flex: 1; }
  .drop { position: fixed; inset: 8px; border: 2px dashed var(--accent); border-radius: var(--r4); background: var(--accent-soft); display: grid; place-items: center; z-index: 85; pointer-events: none; }
  .drop.ro { border-color: var(--warn); background: rgba(233, 180, 76, 0.08); }
  .drop.ro :global(svg) { color: var(--warn); }
  .drop .card { padding: 20px 28px; text-align: center; }
  .drop h3 { margin: 8px 0 2px; font-size: 16px; }
  .drop p { margin: 0; color: var(--text2); }
  @media (max-width: 760px) { .app { grid-template-columns: minmax(0, 1fr); } .app > :global(.rail) { display: none; } }
</style>
