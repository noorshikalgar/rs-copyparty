<script lang="ts">
  import { FolderPlus, CircleAlert } from '@lucide/svelte';
  import { newFolder } from '../lib/layers.svelte';
  import { app, refresh } from '../lib/state.svelte';
  import { ApiError } from '../lib/api';
  import { pop, fade } from '../lib/motion';

  let { onClose }: { onClose: () => void } = $props();
  let name = $state('');
  let error = $state('');
  let busy = $state(false);
  let input = $state<HTMLInputElement>();
  const BAD = /[\\/<>:"|?*\x00-\x1f]/;

  $effect(() => {
    if (newFolder.open) {
      name = '';
      error = '';
      busy = false;
      queueMicrotask(() => input?.focus());
    }
  });
  // Explain a bad name while typing, before the server has to.
  const hint = $derived(
    BAD.test(name) ? 'Names can’t contain / \\ : * ? " < > |' : name.startsWith('.') ? 'Names starting with a dot are hidden, so they aren’t allowed.' : '',
  );

  function close() {
    if (busy) return;
    newFolder.open = false;
    onClose();
  }
  async function submit(e: SubmitEvent) {
    e.preventDefault();
    const n = name.trim();
    if (!n) return void (error = 'Type a name for the folder.');
    if (hint) return void (error = hint);
    busy = true;
    try {
      const res = await fetch('/api/mkdir', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ dir: app.path, name: n }) });
      if (!res.ok) {
        const b = await res.json().catch(() => ({}));
        throw new ApiError(res.status, b.code ?? 'http', b.error ?? 'Couldn’t make the folder.');
      }
      busy = false;
      newFolder.open = false;
      await refresh(n, true);
      onClose();
    } catch (err) {
      busy = false;
      error = (err as ApiError).status === 0 || (err as Error).name === 'TypeError' ? 'Can’t reach the server.' : (err as Error).message;
      input?.select();
    }
  }
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape') { e.preventDefault(); close(); }
  }
</script>

{#if newFolder.open}
  <div class="scrim" onclick={close} role="presentation" in:fade out:fade={{ out: true }}></div>
  <div class="dlg card" role="dialog" aria-modal="true" aria-labelledby="nf-h" tabindex="-1" onkeydown={key} in:pop={{ y: 8 }} out:pop={{ out: true, y: 8 }}>
    <form onsubmit={submit} novalidate>
      <h2 id="nf-h"><FolderPlus size={18} strokeWidth={1.75} />New folder</h2>
      <input bind:this={input} bind:value={name} aria-label="Folder name" placeholder="Folder name" spellcheck="false" autocomplete="off"
        aria-invalid={!!(error || hint)} aria-describedby="nf-err" disabled={busy} oninput={() => (error = '')} />
      <div class="err" id="nf-err" role="alert">{#if error || hint}<span><CircleAlert size={14} strokeWidth={2} />{error || hint}</span>{/if}</div>
      <div class="row">
        <button type="button" class="btn" onclick={close}>Cancel</button>
        <button type="submit" class="btn primary" disabled={busy}>{busy ? 'Creating…' : 'Create'}</button>
      </div>
    </form>
  </div>
{/if}

<style>
  .dlg { position: fixed; left: 50%; top: 20vh; translate: -50% 0; width: min(360px, calc(100vw - 32px)); z-index: 85; padding: 18px; outline: none; }
  form { display: grid; gap: 10px; }
  h2 { margin: 0 0 4px; font-size: 15px; font-weight: 600; display: flex; gap: 8px; align-items: center; }
  h2 :global(svg) { color: var(--accent); }
  input { height: 36px; border-radius: var(--r2); border: 1px solid var(--line2); background: var(--surface); color: var(--text); padding: 0 10px; font-size: 14px; }
  input:focus { outline: none; border-color: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); }
  input[aria-invalid='true'] { border-color: var(--danger); }
  .err { min-height: 18px; font-size: 12.5px; color: var(--danger); }
  .err span { display: flex; gap: 6px; align-items: flex-start; }
  .err :global(svg) { flex: none; margin-top: 2px; }
  .row { display: flex; justify-content: flex-end; gap: 8px; }
</style>
