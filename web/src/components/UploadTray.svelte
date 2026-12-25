<script lang="ts">
  import { ChevronDown, ChevronUp, X, RotateCcw, CircleCheck, CircleAlert, Upload } from '@lucide/svelte';
  import { uploads, cancel, retry, clearFinished, active, type Job } from '../lib/upload.svelte';
  import { sizeText } from '../lib/format';
  import { pop } from '../lib/motion';

  const jobs = $derived(uploads.jobs);
  const busy = $derived(jobs.some((j) => j.state === 'queued' || j.state === 'hashing' || j.state === 'sending'));
  const total = $derived(jobs.filter((j) => j.state !== 'cancelled'));
  const finished = $derived(total.filter((j) => j.state === 'done').length);
  const failed = $derived(jobs.filter((j) => j.state === 'failed').length);
  const bytes = $derived(total.reduce((a, j) => a + j.file.size, 0));
  const doneBytes = $derived(total.reduce((a, j) => a + (j.state === 'done' ? j.file.size : j.state === 'sending' ? j.done : 0), 0));
  const now = $derived(jobs.find((j) => j.state === 'sending' || j.state === 'hashing'));
  const left = $derived(now && now.rate > 0 ? (bytes - doneBytes) / now.rate : 0);

  const title = $derived(
    busy
      ? `Uploading ${Math.min(finished + 1, total.length)} of ${total.length}`
      : failed
        ? `${failed} ${failed === 1 ? 'upload' : 'uploads'} failed`
        : `${finished} ${finished === 1 ? 'file' : 'files'} uploaded`,
  );
  /** Thousands of rows would only slow a phone down: what failed, what is going on, and what comes next. */
  const view = $derived.by(() => {
    if (jobs.length <= 100) return jobs;
    const rank = { failed: 0, sending: 1, hashing: 1, queued: 2, done: 3, cancelled: 4 };
    return [0, 1, 2, 3, 4].flatMap((r) => jobs.filter((j) => rank[j.state] === r)).slice(0, 100);
  });
  const eta = (s: number) => (s < 60 ? `${Math.max(1, Math.round(s))} s left` : `${Math.round(s / 60)} min left`);
  function line(j: Job) {
    switch (j.state) {
      case 'queued': return 'Waiting';
      case 'hashing': return `Checking · ${Math.floor((j.done / Math.max(1, j.file.size)) * 100)}%`;
      case 'sending': return `${sizeText(j.done)} of ${sizeText(j.file.size)}${j.rate ? ` · ${sizeText(j.rate)}/s` : ''}`;
      case 'done': return j.dup ? (j.name !== j.file.name ? `Already here as ${j.name}` : 'Already here, skipped') : j.name !== j.file.name ? `Saved as ${j.name}` : sizeText(j.file.size);
      case 'failed': return j.error;
      case 'cancelled': return 'Cancelled';
    }
  }
  // Leaving the page would stop uploads: ask first.
  $effect(() => {
    const guard = (e: BeforeUnloadEvent) => { if (active()) e.preventDefault(); };
    addEventListener('beforeunload', guard);
    return () => removeEventListener('beforeunload', guard);
  });
</script>

{#if jobs.length}
  <section class="tray card" aria-label="Uploads" in:pop={{ y: 8 }} out:pop={{ out: true, y: 8 }}>
    <header>
      <span class="st" class:ok={!busy && !failed} class:bad={!busy && failed}>
        {#if busy}<Upload size={16} />{:else if failed}<CircleAlert size={16} />{:else}<CircleCheck size={16} />{/if}
      </span>
      <div class="t">
        <b>{title}</b>
        {#if busy}<span>{sizeText(doneBytes)} of {sizeText(bytes)}{left ? ` · ${eta(left)}` : ''}</span>{/if}
      </div>
      <button class="btn sm" onclick={() => (uploads.open = !uploads.open)} data-tip={uploads.open ? 'Hide list' : 'Show list'} aria-label={uploads.open ? 'Hide list' : 'Show list'} aria-expanded={uploads.open}>
        {#if uploads.open}<ChevronDown size={16} />{:else}<ChevronUp size={16} />{/if}
      </button>
      {#if !busy}<button class="btn sm" onclick={clearFinished} data-tip="Close" aria-label="Close uploads"><X size={16} /></button>{/if}
    </header>
    <div class="bar" role="progressbar" aria-label="Upload progress" aria-valuenow={Math.round((doneBytes / Math.max(1, bytes)) * 100)}><i style:width="{(doneBytes / Math.max(1, bytes)) * 100}%"></i></div>
    {#if uploads.open}
      <ul>
        {#each view as j (j.id)}
          <li class={j.state}>
            <div class="n trunc">{j.file.name}</div>
            <div class="s trunc">{line(j)}</div>
            <div class="acts">
              {#if j.state === 'failed'}<button class="btn sm" onclick={() => retry(j)} data-tip="Try again" aria-label="Try {j.file.name} again"><RotateCcw size={14} /></button>{/if}
              {#if j.state === 'queued' || j.state === 'hashing' || j.state === 'sending'}<button class="btn sm" onclick={() => cancel(j)} data-tip="Cancel" aria-label="Cancel {j.file.name}"><X size={14} /></button>{/if}
              {#if j.state === 'done'}<span class="ok"><CircleCheck size={14} /></span>{/if}
            </div>
            {#if j.state === 'sending' || j.state === 'hashing'}<div class="mini" class:hash={j.state === 'hashing'}><i style:width="{(j.done / Math.max(1, j.file.size)) * 100}%"></i></div>{/if}
          </li>
        {/each}
        {#if jobs.length > view.length}<li class="rest">and {(jobs.length - view.length).toLocaleString()} more</li>{/if}
      </ul>
    {/if}
  </section>
{/if}

<style>
  .tray { position: fixed; right: 16px; bottom: calc(52px + var(--dock-r, 0px)); width: min(360px, calc(100vw - 32px)); z-index: 60; overflow: hidden; transform-origin: right bottom; }
  header { display: flex; align-items: center; gap: 10px; padding: 10px 8px 10px 12px; }
  .st { color: var(--accent); display: flex; }
  .st.ok { color: var(--ok); }
  .st.bad { color: var(--danger); }
  .t { flex: 1; min-width: 0; display: grid; }
  .t b { font-weight: 600; }
  .t span { font-size: 12.5px; color: var(--text3); }
  .bar, .mini { height: 3px; background: var(--line); }
  .bar i, .mini i { display: block; height: 100%; background: var(--accent); transition: width 200ms linear; }
  .mini.hash i { background: var(--text3); }
  ul { list-style: none; margin: 0; padding: 4px; max-height: 240px; overflow: auto; }
  li { display: grid; grid-template-columns: minmax(0, 1fr) auto; column-gap: 8px; padding: 6px 8px; border-radius: var(--r2); }
  li:hover { background: var(--hover); }
  .rest { font-size: 12.5px; color: var(--text3); }
  .n { font-size: 13px; }
  .s { font-size: 12.5px; color: var(--text3); grid-column: 1; }
  .failed .s { color: var(--danger); }
  .acts { grid-row: 1 / span 2; grid-column: 2; display: flex; align-items: center; }
  .ok { color: var(--ok); display: flex; padding: 0 7px; }
  .mini { grid-column: 1 / -1; margin-top: 6px; border-radius: 2px; overflow: hidden; }
  .trunc { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  @media (max-width: 760px) { .tray { bottom: calc(52px + var(--dock, 0px)); } }
  @media (prefers-reduced-motion: reduce) { .bar i, .mini i { transition: none; } }
</style>
