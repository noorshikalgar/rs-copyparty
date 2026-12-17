<script lang="ts">
  import { Files, HardDrive, Lock, CircleCheck, WifiOff } from '@lucide/svelte';
  import { app } from '../lib/state.svelte';
  import { sizeText, ago } from '../lib/format';

  const files = $derived(app.items.filter((x) => x.kind === 'file'));
  const bytes = $derived(files.reduce((a, b) => a + b.size, 0));
  const sel = $derived(app.items.filter((x) => app.sel.has(x.name)));
  const selBytes = $derived(sel.reduce((a, b) => a + b.size, 0));
  const offline = $derived(app.error?.offline ?? false);
</script>

<footer class="status">
  {#if !app.error || app.items.length}
  <span data-tip={`${app.items.length - files.length} ${app.items.length - files.length === 1 ? 'folder' : 'folders'}, ${files.length} ${files.length === 1 ? 'file' : 'files'}`}><Files size={14} /><b>{app.items.length}</b> {app.items.length === 1 ? 'item' : 'items'}</span>
  <span data-tip="Total size of the files in this folder (not counting subfolders)"><HardDrive size={14} /><b>{sizeText(bytes)}</b></span>
  {#if sel.length}<span><b>{sel.length}</b> selected{#if selBytes}&nbsp;·&nbsp;<b>{sizeText(selBytes)}</b>{/if}</span>{/if}
  {/if}
  <span class="grow"></span>
  {#if offline}
    <span class="st-warn" data-tip="Last updated {ago(app.fetchedAt)}"><WifiOff size={14} />Offline</span>
  {/if}
  {#if app.readOnly}
    <span class="st-warn" data-tip="You can browse and download. Uploads, renames and deletes are off for {app.volName}."><Lock size={14} />Read-only</span>
  {:else}
    <span class="st-ok"><CircleCheck size={14} />Read &amp; write</span>
  {/if}
</footer>

<style>
  .status { display: flex; align-items: center; gap: 16px; padding: 0 16px; height: 36px; border-top: 1px solid var(--line); font-size: 12.5px; color: var(--text3); }
  .status span { display: flex; align-items: center; gap: 6px; white-space: nowrap; }
  b { color: var(--text2); font-weight: 500; }
  .grow { flex: 1; }
</style>
