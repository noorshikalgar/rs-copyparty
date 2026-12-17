<script lang="ts">
  import { onMount } from 'svelte';
  import { Lock } from '@lucide/svelte';
  import { app, go, up, refresh, loadInfo } from './lib/state.svelte';
  import { menu, palette, preview, signin } from './lib/layers.svelte';
  import { pathFromLocation, join } from './lib/api';
  import { itemMenu, openPreview, downloadTargets, copyLinks, toggleView, toggleRail, readOnlyToast } from './lib/actions';
  import { fade } from './lib/motion';
  import Rail from './components/Rail.svelte';
  import Header from './components/Header.svelte';
  import FileList from './components/FileList.svelte';
  import StatusBar from './components/StatusBar.svelte';
  import ContextMenu from './components/ContextMenu.svelte';
  import Tooltip from './components/Tooltip.svelte';
  import Toasts from './components/Toasts.svelte';
  import Preview from './components/Preview.svelte';
  import Palette from './components/Palette.svelte';
  import Player from './components/Player.svelte';
  import SignIn from './components/SignIn.svelte';

  let list = $state<ReturnType<typeof FileList>>();

  // ----- theme: system / light / dark -----
  const sysLight = matchMedia('(prefers-color-scheme: light)');
  let sys = $state(sysLight.matches ? 'light' : 'dark');
  const resolved = $derived<'dark' | 'light' | 'black'>(app.theme === 'system' ? (sys as 'dark' | 'light') : app.theme);
  $effect(() => {
    document.documentElement.dataset.theme = resolved;
  });
  // Focus rings only for keyboard users (body class, read by CSS everywhere).
  $effect(() => {
    document.body.classList.toggle('kb', app.kb);
  });
  // The tab title follows the folder; the volume name arrives a moment after the first listing.
  $effect(() => {
    const name = app.path.split('/').pop() || (app.info ? app.rootName : '');
    document.title = name ? `${name} — rs-copyparty` : 'rs-copyparty';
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

  function toggleTheme() {
    // Cycle: dark → black metal → light → dark.
    app.theme = resolved === 'dark' ? 'black' : resolved === 'black' ? 'light' : 'dark';
    app.savePrefs();
  }
  function systemTheme() {
    app.theme = 'system';
    app.savePrefs();
  }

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
    if (menu.open || palette.open || preview.index >= 0 || signin.open) return; // those layers handle their own keys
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
    if (mod || e.altKey) return;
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
        return openPreview(app.cur, list?.rowRect(app.cur));
      }
      case ' ': {
        e.preventDefault();
        const it = app.items[app.cur];
        if (it?.kind === 'dir') return void go(join(app.path, it.name));
        return openPreview(app.cur, list?.rowRect(app.cur));
      }
      case 'Backspace': e.preventDefault(); return up();
      case 'Escape': app.sel.clear(); return;
      case '/': e.preventDefault(); palette.open = true; return;
      case 'Delete': return readOnlyToast('nothing was deleted');
      case 'F2': e.preventDefault(); return readOnlyToast('names can’t be changed');
      case 'ContextMenu': break;
      default:
        switch (lower) {
          case 'g': return toggleView();
          case '[': return toggleRail();
          case 'd': return downloadTargets();
          case 'r': return void refresh();
          case 'u': return readOnlyToast('nothing can be uploaded here');
          case 'n': return readOnlyToast('you can’t make folders here');
          case 'm': return readOnlyToast('nothing can be moved');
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

  function closePreview() {
    preview.index = -1;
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
    if (app.readOnly) readOnlyToast('nothing was uploaded');
  }

  onMount(() => {
    sysLight.addEventListener('change', (e) => (sys = e.matches ? 'light' : 'dark'));
    const pop = () => go(pathFromLocation(), { push: false });
    addEventListener('popstate', pop);
    loadInfo();
    go(pathFromLocation(), { push: false }).then(() => list?.focus());
    // Refresh quietly when the tab comes back, so lists aren't stale after a while away.
    const vis = () => document.visibilityState === 'visible' && Date.now() - app.fetchedAt > 10_000 && refresh();
    document.addEventListener('visibilitychange', vis);
    return () => {
      removeEventListener('popstate', pop);
      document.removeEventListener('visibilitychange', vis);
    };
  });
</script>

<svelte:window onkeydown={key} onkeydowncapture={anyKey} onpointerdowncapture={() => (app.kb = false)}
  ondragenter={dragenter} ondragover={dragover} ondragleave={dragleave} ondrop={drop} />

<div class="app" class:mini={app.rail === 'mini'} class:islands={app.layout === 'islands'}>
  <Rail onTheme={toggleTheme} theme={resolved} />
  <main class="sheet">
    <Header />
    <FileList bind:this={list} />
    <StatusBar />
  </main>
</div>

<ContextMenu />
<Preview onClose={closePreview} />
<Palette onTheme={toggleTheme} onSystemTheme={systemTheme} onClose={() => list?.focus()} />
<SignIn onClose={() => list?.focus()} />
<Player />
<Toasts />
<Tooltip />

{#if dropping}
  <div class="drop" class:ro={app.readOnly} in:fade out:fade={{ out: true }}>
    <div class="card">
      <Lock size={40} strokeWidth={1.25} />
      <h3>{app.volName} is read-only</h3>
      <p>Ask the owner for write access to upload here.</p>
    </div>
  </div>
{/if}

<style>
  .app { display: grid; grid-template-columns: 240px minmax(0, 1fr); height: 100%; transition: grid-template-columns 160ms cubic-bezier(0.2, 0, 0, 1); }
  .app.mini { grid-template-columns: 56px minmax(0, 1fr); }
  /* Islands: sidebar and files float as rounded cards on the background, with a gap between them. */
  .app.islands { padding: 8px; gap: 8px; background: var(--bg); }
  .app.islands.mini { grid-template-columns: 56px minmax(0, 1fr); }
  .app.islands > :global(.rail), .app.islands > .sheet { border: 1px solid var(--line); border-radius: var(--r4); background: var(--surface); overflow: hidden; }
  .app.islands > :global(.rail) { overflow-y: auto; }
  @media (prefers-reduced-motion: reduce) { .app { transition: none; } }
  .sheet { display: flex; flex-direction: column; min-height: 0; min-width: 0; background: var(--surface); }
  .sheet > :global(.rows) { flex: 1; }
  .drop { position: fixed; inset: 8px; border: 2px dashed var(--accent); border-radius: var(--r4); background: var(--accent-soft); display: grid; place-items: center; z-index: 85; pointer-events: none; }
  .drop.ro { border-color: var(--warn); background: rgba(233, 180, 76, 0.08); }
  .drop.ro :global(svg) { color: var(--warn); }
  .drop .card { padding: 20px 28px; text-align: center; }
  .drop h3 { margin: 8px 0 2px; font-size: 16px; }
  .drop p { margin: 0; color: var(--text2); }
  @media (max-width: 760px) { .app { grid-template-columns: minmax(0, 1fr); } .app > :global(.rail) { display: none; } }
</style>
