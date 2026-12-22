<script lang="ts">
  // "Move to…": pick a folder by typing. Candidates are folders seen this session, volumes you can upload to, and the parent.
  import { FolderInput, Folder, CornerLeftUp } from '@lucide/svelte';
  import { moveDlg } from '../lib/layers.svelte';
  import { app, seenDirs } from '../lib/state.svelte';
  import { parent } from '../lib/api';
  import { moveTo } from '../lib/actions';
  import { pop, fade } from '../lib/motion';

  let { onClose }: { onClose: () => void } = $props();
  let q = $state('');
  let on = $state(0);
  let input = $state<HTMLInputElement>();
  let error = $state('');
  let busy = false;

  const from = $derived(moveDlg.paths);
  const label = (p: string) => '/' + p;
  const dirs = $derived.by(() => {
    const volumes = (app.info?.volumes ?? []).filter((v) => v.perms.write).map((v) => v.url);
    const all = new Set([...seenDirs, ...volumes, parent(app.path)]);
    return [...all]
      .filter((d) => d !== app.path && !from.some((f) => d === f || d.startsWith(f + '/')))
      .filter((d) => !q || d.toLowerCase().includes(q.toLowerCase().replace(/^\/+/, '')))
      .sort((a, b) => (a === parent(app.path) ? -1 : b === parent(app.path) ? 1 : a.localeCompare(b)))
      .slice(0, 50);
  });
  $effect(() => {
    if (moveDlg.open) {
      q = '';
      on = 0;
      error = '';
      queueMicrotask(() => input?.focus());
    }
  });
  $effect(() => {
    void dirs;
    on = 0;
  });

  function close() {
    moveDlg.open = false;
    onClose();
  }
  async function pick(d: string | undefined) {
    if (d == null || busy) return;
    busy = true;
    try {
      await moveTo(from, d);
      close();
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
    }
  }
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape') { e.preventDefault(); close(); }
    else if (e.key === 'ArrowDown') { e.preventDefault(); on = Math.min(dirs.length - 1, on + 1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); on = Math.max(0, on - 1); }
    else if (e.key === 'Enter') { e.preventDefault(); void pick(dirs[on]); }
    else if (e.key === 'Tab') e.preventDefault();
  }
</script>

{#if moveDlg.open}
  <div class="scrim" onclick={close} role="presentation" in:fade out:fade={{ out: true }}></div>
  <div class="dlg card" role="dialog" aria-modal="true" aria-label="Move to" in:pop={{ y: -6 }} out:pop={{ out: true, y: -6 }}>
    <div class="q">
      <FolderInput size={18} strokeWidth={1.75} />
      <input bind:this={input} bind:value={q} onkeydown={key} placeholder="Move {from.length === 1 ? from[0].split('/').pop() : `${from.length} items`} to…"
        autocomplete="off" spellcheck="false" role="combobox" aria-expanded="true" aria-controls="mv-list" aria-activedescendant="mv-{on}" />
      <kbd>Esc</kbd>
    </div>
    {#if error}<div class="err" role="alert">{error}</div>{/if}
    <div class="res" id="mv-list" role="listbox">
      {#each dirs as d, i (d)}
        <button class="mi" class:on={on === i} id="mv-{i}" role="option" aria-selected={on === i} tabindex="-1" onpointermove={() => (on = i)} onclick={() => pick(d)}>
          {#if d === parent(app.path)}<CornerLeftUp size={16} strokeWidth={1.75} />{:else}<Folder size={16} strokeWidth={1.75} />{/if}
          <span class="grow trunc">{d === parent(app.path) ? `Up to ${d.split('/').pop() || app.rootName}` : label(d)}</span>
        </button>
      {:else}
        <div class="none">No folder matches “{q}”. Folders you have opened appear here.</div>
      {/each}
    </div>
  </div>
{/if}

<style>
  .dlg { position: fixed; left: 50%; top: 14vh; translate: -50% 0; width: min(520px, calc(100vw - 48px)); z-index: 85; overflow: hidden; }
  .q { display: flex; align-items: center; gap: 10px; padding: 0 14px; border-bottom: 1px solid var(--line2); color: var(--text3); }
  .q input { flex: 1; height: 46px; border: 0; background: none; font-size: 14px; color: var(--text); min-width: 0; outline: none; }
  .res { max-height: min(50vh, 380px); overflow: auto; padding: 4px; }
  .grow { flex: 1; min-width: 0; }
  .trunc { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .none { padding: 20px; text-align: center; color: var(--text3); }
  .err { padding: 8px 14px; color: var(--danger); font-size: 12.5px; border-bottom: 1px solid var(--line2); }
</style>
