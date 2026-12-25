<script lang="ts">
  // One line above the files when a disk is nearly full.
  import { TriangleAlert, X } from '@lucide/svelte';
  import { lowDisk, hush } from '../lib/server.svelte';
  import { palette } from '../lib/layers.svelte';
  import { canFindDupes, findDupes } from '../lib/dupes.svelte';
  import { sizeText } from '../lib/format';

  const low = $derived(lowDisk());
  const names = $derived(!low ? '' : low.names.length > 2 ? `${low.names[0]} and ${low.names.length - 1} more` : low.names.join(' and '));
</script>

{#if low}
  <div class="disk" role="status">
    <TriangleAlert size={16} />
    <span class="t"><b>Disk nearly full.</b> {sizeText(low.free)} left for {names}.</span>
    <button class="btn" onclick={() => Object.assign(palette, { open: true, start: 'size' })}>Biggest files</button>
    {#if canFindDupes()}<button class="btn wide" onclick={() => findDupes()}>Duplicates</button>{/if}
    <button class="btn sm" onclick={hush} aria-label="Hide until tomorrow" data-tip="Hide until tomorrow"><X size={16} /></button>
  </div>
{/if}

<style>
  .disk { display: flex; align-items: center; gap: 10px; min-height: 40px; padding: 4px 8px 4px 16px; border-bottom: 1px solid var(--line); background: color-mix(in srgb, var(--warn) 10%, var(--surface)); font-size: 13.5px; color: var(--text); }
  .disk > :global(svg) { flex: none; color: var(--warn); }
  .t { flex: 1; min-width: 0; }
  .btn { flex: none; color: var(--text); }
  @media (max-width: 560px) { .wide { display: none; } }
</style>
