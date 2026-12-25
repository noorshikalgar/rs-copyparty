<script lang="ts">
  import { Files, HardDrive, Lock, CircleCheck, WifiOff, X, Download, Ellipsis } from '@lucide/svelte';
  import { app } from '../lib/state.svelte';
  import { downloadTargets, itemMenu } from '../lib/actions';
  import { drag } from '../lib/drag.svelte';
  import { sizeText, ago } from '../lib/format';

  const files = $derived(app.items.filter((x) => x.kind === 'file'));
  const bytes = $derived(files.reduce((a, b) => a + b.size, 0));
  const sel = $derived(app.items.filter((x) => app.sel.has(x.name)));
  const selBytes = $derived(sel.reduce((a, b) => a + b.size, 0));
  const offline = $derived(app.error?.offline ?? false);
</script>

{#if app.picking && sel.length}
<!-- Picking by touch: what is picked and what can be done with it, where the thumb is. -->
<footer class="status pick" aria-label="Picked files">
  <button class="btn" onclick={() => app.sel.clear()} aria-label="Stop picking" data-tip="Stop picking"><X size={18} /></button>
  <span class="n"><b>{sel.length}</b> picked{#if selBytes}&nbsp;·&nbsp;{sizeText(selBytes)}{/if}</span>
  <span class="grow"></span>
  <button class="btn" onclick={downloadTargets} aria-label="Download picked files" data-tip="Download"><Download size={18} /></button>
  <button class="btn" aria-haspopup="menu" aria-label="Actions for picked files" data-tip="More actions"
    onclick={(e) => { const r = e.currentTarget.getBoundingClientRect(); itemMenu(r.right, r.bottom, { alignRight: true, flipY: r.top - 4, fromKey: e.detail === 0 }); }}><Ellipsis size={18} /></button>
</footer>
{:else}
<footer class="status">
  {#if (!app.error && !app.uploadOnly) || app.items.length}
  <span data-tip={`${app.items.length - files.length} ${app.items.length - files.length === 1 ? 'folder' : 'folders'}, ${files.length} ${files.length === 1 ? 'file' : 'files'}`}><Files size={14} /><b>{app.items.length}</b> {app.filter.size ? `of ${app.all.length} ` : ''}{app.all.length === 1 ? 'item' : 'items'}</span>
  <span class:less={sel.length > 0} data-tip={app.filter.size ? 'Total size of the files shown' : 'Total size of the files in this folder (not counting subfolders)'}><HardDrive size={14} /><b>{sizeText(bytes)}</b></span>
  {#if sel.length}<span><b>{sel.length}</b> selected{#if selBytes}&nbsp;·&nbsp;<b>{sizeText(selBytes)}</b>{/if}</span>{/if}
  {/if}
  <span class="grow"></span>
  {#if drag.paths.length}<span class="hint">{#if drag.over !== null}{drag.copy ? 'Copy' : 'Move'} to <b>{drag.over.split('/').pop() || app.rootName}</b>{:else}Drop on a folder to move. Hold Ctrl to copy.{/if}</span>{/if}
  {#if offline}
    <span class="st-warn" data-tip="Last updated {ago(app.fetchedAt)}"><WifiOff size={14} />Offline</span>
  {/if}
  <!-- Access badge only for a folder that is actually open: not on errors, not on folders that only hold volumes. -->
  {#if !app.error && (app.perms.read || app.perms.write)}
    {#if app.readOnly}
      <span class="st-warn" data-tip="{app.writeWhy}. You can browse and download."><Lock size={14} />Read-only</span>
    {:else}
      <span class="st-ok" data-tip={app.accessLabel.tip}><CircleCheck size={14} />{app.accessLabel.label}</span>
    {/if}
  {/if}
</footer>
{/if}

<style>
  .status { display: flex; align-items: center; gap: 16px; padding: 0 16px; height: 36px; border-top: 1px solid var(--line); font-size: 12.5px; color: var(--text3); }
  .status span { display: flex; align-items: center; gap: 6px; white-space: nowrap; }
  .status.pick { height: 52px; padding: 0 8px; gap: 4px; background: var(--raise); }
  .pick .btn { height: 44px; min-width: 44px; }
  .pick .n { font-size: 14px; color: var(--text2); }
  .pick .n b { color: var(--text); font-weight: 600; }
  b { color: var(--text2); font-weight: 500; }
  .grow { flex: 1; }
  /* A phone has no room for both sizes: the selection counts more. */
  @media (max-width: 760px) { .status { gap: 12px; overflow: hidden; } .status .less { display: none; } }
</style>
