<script lang="ts">
  // Back up photos from a phone: where to, then the phone's own picker. Only new ones are sent.
  import { ImageUp, Folder, CircleAlert, Check } from '@lucide/svelte';
  import { untrack } from 'svelte';
  import { backup, lastBackup, goodFor, run, volumeOf } from '../lib/backup.svelte';
  import { app } from '../lib/state.svelte';
  import { toast } from '../lib/layers.svelte';
  import { ago } from '../lib/format';
  import { baseName } from '../lib/api';
  import { pop, fade } from '../lib/motion';

  let { onClose }: { onClose: () => void } = $props();
  let box = $state<HTMLElement>();
  let picker = $state<HTMLInputElement>();
  let dirs = $state<string[]>([]);
  let dir = $state('');
  let last = $state<ReturnType<typeof lastBackup>>(null);
  let error = $state('');
  let checking = $state<{ n: number; of: number } | null>(null);

  $effect(() => {
    if (!backup.open) return;
    untrack(() => {
      last = lastBackup();
      error = '';
      checking = null;
      const here = app.virtual || app.uploadOnly ? null : app.path;
      dirs = [...new Set([last?.dir, here])].filter((d): d is string => d != null && goodFor(d));
      dir = dirs[0] ?? '';
    });
    queueMicrotask(() => box?.focus());
  });
  const label = (d: string) => app.info?.volumes.find((v) => v.url === d)?.name ?? baseName(d);

  function close() {
    if (checking) return;
    backup.open = false;
    onClose();
  }
  async function picked() {
    const files = [...(picker?.files ?? [])];
    if (picker) picker.value = '';
    if (!files.length) return;
    error = '';
    checking = { n: 0, of: files.length };
    try {
      const r = await run(files, dir, (n) => checking && (checking.n = n));
      checking = null;
      close();
      const old = r.there ? `${r.there.toLocaleString()} already here` : '';
      toast(
        r.fresh ? `Backing up ${r.fresh.toLocaleString()}${old ? `, ${old}` : ''}. Keep this page open.` : `Nothing new: ${files.length === 1 ? 'it is' : `all ${files.length.toLocaleString()} are`} already here.`,
        { icon: r.fresh ? ImageUp : Check, kind: 'ok', ms: 8000 },
      );
    } catch (e) {
      checking = null;
      error = (e as Error).message;
    }
  }
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape') { e.preventDefault(); close(); }
    if (e.key === 'Tab' && box) {
      const f = [...box.querySelectorAll<HTMLElement>('button:not(:disabled)')];
      const i = f.indexOf(document.activeElement as HTMLElement);
      if (e.shiftKey && i <= 0) { e.preventDefault(); f.at(-1)?.focus(); }
      else if (!e.shiftKey && i === f.length - 1) { e.preventDefault(); f[0]?.focus(); }
    }
  }
</script>

{#if backup.open}
  <div class="scrim" onclick={close} role="presentation" in:fade out:fade={{ out: true }}></div>
  <div class="dlg card" bind:this={box} role="dialog" aria-modal="true" aria-labelledby="bk-h" tabindex="-1" onkeydown={key} in:pop={{ y: 8 }} out:pop={{ out: true, y: 8 }}>
    <h2 id="bk-h"><ImageUp size={18} strokeWidth={1.75} />Back up photos</h2>
    {#if checking}
      <div class="busy" role="status">
        <b>Looking for new photos…</b>
        <div class="bar"><i style:width="{(checking.n / checking.of) * 100}%"></i></div>
        <span>{checking.n.toLocaleString()} of {checking.of.toLocaleString()}</span>
      </div>
    {:else if !dirs.length}
      <p class="note">First open the folder the photos should go to. It has to be one you can add files to.</p>
      <div class="row"><button class="btn primary" onclick={close}>OK</button></div>
    {:else}
      <p class="note">Pick all your photos and videos. Only the ones that aren’t in <b>{volumeOf(dir)?.name}</b> yet are sent.</p>
      <div class="lbl" id="bk-to">Into</div>
      <div class="opts" role="radiogroup" aria-labelledby="bk-to">
        {#each dirs as d (d)}
          <button type="button" role="radio" class="o" aria-checked={dir === d} onclick={() => (dir = d)}>
            <Folder size={16} strokeWidth={1.75} />
            <span class="t"><b>{label(d)}</b><span>{d === last?.dir ? `Last time, ${ago(last.at)}` : 'The folder you have open'}</span></span>
            <span class="dot" aria-hidden="true">{#if dir === d}<Check size={12} strokeWidth={3} />{/if}</span>
          </button>
        {/each}
      </div>
      {#if error}<div class="err" role="alert"><CircleAlert size={14} strokeWidth={2} />{error}</div>{/if}
      <div class="row">
        <button class="btn" onclick={close}>Cancel</button>
        <button class="btn primary" onclick={() => picker?.click()}>Choose photos</button>
      </div>
    {/if}
    <input bind:this={picker} type="file" accept="image/*,video/*" multiple hidden onchange={picked} aria-label="Photos to back up" />
  </div>
{/if}

<style>
  .dlg { position: fixed; left: 50%; top: 16vh; translate: -50% 0; width: min(400px, calc(100vw - 32px)); z-index: 85; padding: 18px; outline: none; display: grid; gap: 12px; grid-template-columns: minmax(0, 1fr); }
  h2 { margin: 0; font-size: 15px; font-weight: 600; display: flex; gap: 8px; align-items: center; }
  h2 :global(svg) { color: var(--accent); }
  .note { margin: 0; color: var(--text2); font-size: 13.5px; line-height: 1.5; }
  .note b { color: var(--text); font-weight: 600; }
  .lbl { font-size: 12.5px; color: var(--text3); font-weight: 600; margin-bottom: -6px; }
  .opts { display: grid; gap: 6px; }
  .o { display: flex; align-items: center; gap: 12px; padding: 8px 12px; min-height: 52px; border-radius: var(--r2); border: 1px solid var(--line2); text-align: left; cursor: pointer; color: var(--text2); }
  .o:hover { border-color: var(--text3); background: var(--hover); }
  .o[aria-checked='true'] { border-color: var(--accent); }
  .o:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .t { flex: 1; min-width: 0; display: grid; gap: 1px; }
  .t b { font-size: 13.5px; font-weight: 600; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .t span { font-size: 12.5px; }
  .dot { flex: none; width: 18px; height: 18px; border-radius: 50%; border: 1px solid var(--line2); display: grid; place-items: center; }
  .o[aria-checked='true'] .dot { background: var(--accent); border-color: var(--accent); color: var(--on-accent); }
  .err { display: flex; gap: 6px; align-items: flex-start; font-size: 12.5px; color: var(--danger); }
  .err :global(svg) { flex: none; margin-top: 2px; }
  .row { display: flex; justify-content: flex-end; gap: 8px; }
  .row .btn { min-height: 40px; }
  .busy { display: grid; gap: 8px; justify-items: center; padding: 16px 0; font-size: 13px; color: var(--text2); font-variant-numeric: tabular-nums; }
  .busy b { font-size: 14px; color: var(--text); font-weight: 600; }
  .bar { width: 70%; height: 4px; border-radius: 2px; background: var(--line2); overflow: hidden; }
  .bar i { display: block; height: 100%; background: var(--accent); transition: width 0.2s linear; }
</style>
