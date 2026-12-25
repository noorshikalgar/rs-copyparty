<script lang="ts">
  // Settings, Server: what an admin sets for everyone. So far: when a disk counts as nearly full.
  import { TriangleAlert } from '@lucide/svelte';
  import { app } from '../lib/state.svelte';
  import { LIMITS, setDiskWarn } from '../lib/server.svelte';
  import { sizeText } from '../lib/format';

  const limit = $derived(app.info?.disk_warn ?? null);
  // A limit set by hand in the file shows too.
  const choices = $derived(limit && !LIMITS.includes(limit) ? [...LIMITS, limit].sort((a, b) => a - b) : LIMITS);
  let last = 10e9;
  $effect(() => {
    if (limit) last = limit;
  });
  let error = $state('');
  let busy = $state(false);
  let pick = $state<HTMLSelectElement>();

  async function set(n: number | null) {
    busy = true;
    error = '';
    try {
      await setDiskWarn(n);
    } catch (e) {
      error = `Not saved. ${(e as Error).message}`;
    }
    busy = false;
    if (pick && limit) pick.value = String(limit);
  }
  const whole = (n: number) => sizeText(n).replace('.0', '');
</script>

<div class="group">
  <div class="row">
    <div class="txt"><span class="lbl" id="lbl-warn">Warn when a disk is nearly full</span><span class="hint">Shown to people who can add or delete files, and in the log</span></div>
    <button class="switch" role="switch" aria-checked={limit !== null} aria-labelledby="lbl-warn" disabled={busy} onclick={() => set(limit === null ? last : null)}><i></i></button>
  </div>
  {#if limit !== null}
    <div class="row">
      <div class="txt"><label class="lbl" for="sv-limit">Nearly full means less than</label>
        <span class="hint">{#if app.volume?.free != null}{app.volName} has {sizeText(app.volume.free)} free now{:else}Free space left on the disk{/if}</span></div>
      <select id="sv-limit" bind:this={pick} value={String(limit)} disabled={busy} onchange={(e) => set(+e.currentTarget.value)}>
        {#each choices as n (n)}<option value={String(n)}>{whole(n)}</option>{/each}
      </select>
    </div>
  {/if}
</div>
{#if error}<p class="err" role="alert"><TriangleAlert size={14} />{error}</p>{/if}

<style>
  select { flex: none; height: 34px; padding: 0 8px; border: 1px solid var(--line2); border-radius: var(--r2); background: var(--surface); color: var(--text); font: inherit; font-size: 13.5px; cursor: pointer; }
  select:hover { background: var(--hover); }
  select:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .err { margin: 0; display: flex; gap: 6px; align-items: center; font-size: 13px; color: var(--danger); }
</style>
