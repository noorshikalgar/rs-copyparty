<script lang="ts">
  import { HardDrive, ChevronRight, Search, List, LayoutGrid, FolderPlus, Upload, Ellipsis, Folder, PanelRight, Download, ChevronLeft, Menu } from '@lucide/svelte';
  import { app, go, up } from '../lib/state.svelte';
  import { openMenu, palette } from '../lib/layers.svelte';
  import { pickFiles, startNewFolder, toggleDetails, downloadShown, phoneMenu } from '../lib/actions';
  import { shareId } from '../lib/api';
  import { drag, dragOver, dropOn } from '../lib/drag.svelte';
  import { visit, untilText } from '../lib/share.svelte';

  const parts = $derived(app.path ? app.path.split('/') : []);
  const to = (i: number) => parts.slice(0, i + 1).join('/');
  // Long paths collapse the middle into "…": first folder, then the last two stay visible.
  const collapse = $derived(parts.length > 4);
  const hidden = $derived(collapse ? parts.slice(1, parts.length - 2).map((p, k) => ({ name: p, path: to(k + 1) })) : []);
  const shown = $derived(
    parts.map((p, i) => ({ name: p, path: to(i), i })).filter((x) => !collapse || x.i === 0 || x.i >= parts.length - 2),
  );

  function more(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    openMenu(hidden.map((h) => ({ label: h.name, icon: Folder, run: () => go(h.path) })), r.left, r.bottom + 4, { fromKey: e.detail === 0, flipY: r.top - 4 });
  }
</script>

<header class="top">
  {#if !shareId}
    <!-- Phones have no sidebar: this menu holds what lives there. -->
    <button class="btn phone" aria-haspopup="menu" aria-label="Menu" data-tip="Volumes, trash, settings"
      onclick={(e) => { const r = e.currentTarget.getBoundingClientRect(); phoneMenu(r.left, r.bottom + 4, e.detail === 0); }}><Menu size={18} /></button>
  {/if}
  <div class="phone where">
    {#if parts.length}<button class="btn" onclick={up} aria-label="Back to {parts.at(-2) ?? app.rootName}" data-tip="Back to {parts.at(-2) ?? app.rootName}"><ChevronLeft size={18} /></button>{/if}
    <span class="trunc">{parts.at(-1) ?? app.rootName}</span>
  </div>
  <nav class="crumbs" aria-label="Folder path">
    <button class="crumb" class:drop={drag.over === ''} ondragover={(e) => dragOver(e, '')} ondragleave={() => (drag.over = null)} ondrop={(e) => dropOn(e, '')} class:here={!parts.length} aria-current={!parts.length ? 'page' : undefined} onclick={() => parts.length && go('')}>
      <HardDrive size={16} strokeWidth={1.75} />{app.rootName}
    </button>
    {#each shown as c (c.path)}
      {@const last = c.i === parts.length - 1}
      <span class="sep" aria-hidden="true"><ChevronRight size={14} strokeWidth={1.75} /></span>
      {#if collapse && c.i === parts.length - 2}
        <button class="crumb" onclick={more} data-tip="Show the {hidden.length} folders in between" aria-label="Show the {hidden.length} folders in between"><Ellipsis size={16} /></button>
        <span class="sep" aria-hidden="true"><ChevronRight size={14} strokeWidth={1.75} /></span>
      {/if}
      <button class="crumb trunc" class:drop={drag.over === c.path} ondragover={(e) => dragOver(e, c.path)} ondragleave={() => (drag.over = null)} ondrop={(e) => dropOn(e, c.path)} class:here={last} aria-current={last ? 'page' : undefined} onclick={() => !last && go(c.path)}>{c.name}</button>
    {/each}
  </nav>

  <button class="search" onclick={() => (palette.open = true)} data-tip={app.info?.features.includes('search') && !shareId ? 'Search all files, or run an action' : 'Search this folder, or run an action'} data-kbd="Ctrl K">
    <Search size={16} strokeWidth={1.75} /><span>Search</span><kbd>Ctrl K</kbd>
  </button>
  <div class="seg" role="group" aria-label="View">
    <button class="btn" aria-pressed={app.view === 'list'} onclick={() => { app.view = 'list'; app.savePrefs(); }} data-tip="List view" data-kbd="G" aria-label="List view"><List size={16} strokeWidth={1.75} /></button>
    <button class="btn" aria-pressed={app.view === 'grid'} onclick={() => { app.view = 'grid'; app.savePrefs(); }} data-tip="Grid view" data-kbd="G" aria-label="Grid view"><LayoutGrid size={16} strokeWidth={1.75} /></button>
  </div>
  <button class="btn details" aria-pressed={app.details} onclick={toggleDetails} data-tip={app.details ? 'Hide details' : 'Show details'} data-kbd="I" aria-label="Details"><PanelRight size={16} strokeWidth={1.75} /></button>
  {#if shareId}
  <!-- Share page: who shared it and until when, and one way to take it all. -->
  {#if visit.info}<span class="shared" data-tip={visit.info.expires ? `Until ${new Date(visit.info.expires).toLocaleString()}` : undefined}>Shared by {visit.info.owner} · {untilText(visit.info.expires)}</span>{/if}
  <button class="btn primary" onclick={downloadShown} data-tip={app.filter.size ? 'Download only the files shown' : `Download ${app.path ? 'this folder' : 'everything'} as one zip`} aria-label={app.filter.size ? 'Download the files shown' : 'Download all'}>
    <Download size={16} strokeWidth={1.75} /><span>Download<span class="all">&nbsp;{app.filter.size ? 'shown' : 'all'}</span></span>
  </button>
  {:else}
  <!-- Disabled buttons stay hoverable (aria-disabled, not disabled) so their tooltip can say why. -->
  <button class="btn mkdir" aria-disabled={app.readOnly} onclick={startNewFolder}
    data-tip={app.writeWhy ?? 'New folder'} data-kbd={app.readOnly ? undefined : 'N'} aria-label="New folder">
    <FolderPlus size={16} strokeWidth={1.75} />
  </button>
  <button class="btn primary" aria-disabled={app.readOnly} onclick={pickFiles}
    data-tip={app.writeWhy ?? 'Upload files, or drop them anywhere'} data-kbd={app.readOnly ? undefined : 'U'} aria-label="Upload">
    <Upload size={16} strokeWidth={1.75} /><span class="up">Upload</span>
  </button>
  {/if}
  {#if app.slow}<div class="progress" role="progressbar" aria-label="Loading"></div>{/if}
</header>

<style>
  .top { display: flex; align-items: center; gap: 8px; padding: 12px 16px; border-bottom: 1px solid var(--line); min-height: 56px; position: relative; }
  .crumbs { display: flex; align-items: center; gap: 2px; min-width: 0; flex: 1; overflow: hidden; }
  .crumb { height: 32px; padding: 0 8px; border-radius: var(--r2); color: var(--text2); display: flex; align-items: center; gap: 6px; white-space: nowrap; min-width: 0; max-width: 240px; overflow: hidden; text-overflow: ellipsis; display: block; line-height: 32px; flex: none; }
  .crumb:first-child { display: flex; }
  .crumb:hover { background: var(--hover); color: var(--text); }
  .crumb.here { color: var(--text); font-weight: 600; cursor: default; flex: 0 1 auto; }
  .crumb.here:hover { background: none; }
  .crumb.drop, .crumb.here.drop { background: var(--accent-soft); color: var(--text); box-shadow: inset 0 0 0 1.5px var(--accent); }
  .sep { color: var(--text3); display: flex; flex: none; }
  .search { height: 32px; display: flex; align-items: center; gap: 8px; padding: 0 6px 0 10px; border: 1px solid var(--line2); border-radius: var(--r2); color: var(--text3); width: 220px; flex: none; }
  .search span { flex: 1; text-align: left; }
  .search:hover { border-color: var(--text3); color: var(--text2); }
  .seg { display: flex; padding: 2px; border-radius: var(--r2); background: var(--raise); gap: 2px; flex: none; }
  .seg .btn { height: 28px; min-width: 28px; }
  .seg .btn[aria-pressed='true'] { background: var(--surface); color: var(--text); box-shadow: 0 1px 2px rgba(0, 0, 0, 0.2); }
  .btn[aria-disabled='true'] { opacity: 0.45; cursor: not-allowed; }
  .btn.primary[aria-disabled='true']:hover { filter: none; }
  .btn:not(.primary)[aria-disabled='true']:hover { background: none; color: var(--text2); }
  .progress { position: absolute; left: 0; right: 0; bottom: -1px; height: 2px; overflow: hidden; }
  .progress::after { content: ''; position: absolute; inset: 0; width: 30%; background: var(--accent); animation: slide 1s ease-in-out infinite; }
  @keyframes slide { from { transform: translateX(-100%); } to { transform: translateX(400%); } }
  .phone { display: none; }
  .where { flex: 1; min-width: 0; align-items: center; font-weight: 600; font-size: 15px; }
  .where span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* No sidebar here: a menu, the way back and the folder's name, which matters more than the whole path. */
  @media (max-width: 760px) {
    .top { gap: 4px; padding: 8px; }
    .phone { display: flex; }
    .crumbs, .mkdir, .up { display: none; }
    .btn { min-width: 36px; height: 36px; }
    .btn.primary { padding: 0 10px; }
    .seg .btn { min-width: 32px; height: 32px; }
    .search { height: 36px; border-color: transparent; }
  }
  @media (max-width: 760px) { .search { width: 36px; padding: 0; justify-content: center; } .search span, .search kbd { display: none; } }
  .shared { font-size: 12.5px; color: var(--text2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; flex: 0 1 auto; }
  .btn.primary { flex: none; white-space: nowrap; }
  /* Phone: who shared it gets its own line, so the folder's name and the button both fit. */
  @media (max-width: 560px) { .top:has(.shared) { flex-wrap: wrap; gap: 6px; padding-inline: 12px; } .shared { order: 1; flex-basis: 100%; } .all { display: none; } }
  /* The panel doesn't fit below 1000 px (see Details), so neither does its switch. */
  @media (max-width: 1000px) { .details { display: none; } }
</style>
