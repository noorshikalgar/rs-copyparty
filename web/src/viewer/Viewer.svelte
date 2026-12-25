<script lang="ts">
  // The file viewer. It takes the whole window: the file gets the room, the frame is one quiet bar.
  // Each kind of file is its own component (FileView picks it) and hangs its buttons and keys into this frame (bar).
  import { X, Download, Link, ChevronLeft, ChevronRight, Maximize, Minimize } from '@lucide/svelte';
  import { app } from '../lib/state.svelte';
  import { preview } from '../lib/layers.svelte';
  import { fileUrl, join } from '../lib/api';
  import { kind, fileType, sizeText } from '../lib/format';
  import { copyLinks, downloadTargets } from '../lib/actions';
  import { fade, pop } from '../lib/motion';
  import FileIcon from '../components/FileIcon.svelte';
  import FileView from './FileView.svelte';
  import { bar, type Nav } from './bar.svelte';

  let { onClose }: { onClose: () => void } = $props();
  let box = $state<HTMLDivElement>();
  let full = $state(false);

  // While a file is being edited it stays as it was opened, whatever a refresh says: typed text is never lost.
  let last: (typeof app.items)[number] | null = null;
  const it = $derived.by(() => {
    if (preview.name === null) return (last = null);
    if (bar.view.busy && last?.name === preview.name) return last;
    return (last = app.items.find((x) => x.name === preview.name && x.kind === 'file') ?? null);
  });
  const open = $derived(it !== null);
  // Everything ← → steps through: files, not folders, not audio (audio plays in the player).
  const ring = $derived(app.items.filter((x) => x.kind === 'file' && kind(x) !== 'audio').map((x) => x.name));
  const own = $derived({ pos: ring.indexOf(preview.name ?? ''), total: ring.length, step });
  // A video that was opened goes on with its list. One that was reached by flipping through the photos goes on with those.
  let walking = $state(false);
  $effect(() => { if (!open) walking = false; });
  const nav: Nav = $derived(bar.outer?.nav ?? (walking ? null : bar.view.nav) ?? own);
  const stepKeys = $derived(bar.view.ownArrows ? ['Shift ←', 'Shift →'] : ['←', '→']);

  function step(d: number) {
    if (ring.length < 2) return;
    if (bar.view.hold) return bar.view.hold(() => step(d));
    const name = ring[(own.pos + d + ring.length) % ring.length];
    walking = true;
    app.selectOnly(app.items.findIndex((x) => x.name === name));
    preview.name = name;
  }

  // Opening adds a history entry, so Back (the button on every phone) closes the viewer instead of leaving the folder.
  $effect(() => {
    if (!open) return;
    if (!history.state?.viewer) history.pushState({ viewer: true }, '');
    queueMicrotask(() => box?.focus());
  });
  // The part that had the focus can go away (next file, a player that gave up): keep the keys working.
  function refocus() {
    queueMicrotask(() => box && !box.contains(document.activeElement) && document.activeElement === document.body && box.focus());
  }
  $effect(() => {
    if (!box) return;
    const o = new MutationObserver(refocus);
    o.observe(box, { childList: true, subtree: true });
    return () => o.disconnect();
  });
  // The file was removed or renamed by someone while it was open.
  $effect(() => {
    if (preview.name !== null && !it && !app.stale) onClose();
  });

  function toggleFull() {
    if (document.fullscreenElement) void document.exitFullscreen();
    else void box?.requestFullscreen().catch(() => {});
  }
  function close() {
    if (bar.view.hold) return bar.view.hold(close);
    if (document.fullscreenElement) void document.exitFullscreen();
    onClose();
  }

  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.defaultPrevented) return;
    const t = e.target as HTMLElement;
    const typing = t.matches('input, textarea, select');
    if (e.key === 'Tab') return trap(e);
    if (bar.view.key?.(e)) return e.preventDefault();
    if (e.key === 'Escape') {
      e.preventDefault();
      if (bar.outer) bar.outer.back();
      else close();
      return;
    }
    if (typing || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === ' ' && !t.closest('button, a, [role=slider], video, audio')) { e.preventDefault(); close(); }
    else if ((e.key === 'ArrowRight' || e.key === 'ArrowLeft') && (!bar.view.ownArrows || e.shiftKey)) { e.preventDefault(); nav.step(e.key === 'ArrowRight' ? 1 : -1); }
    else if (e.key.toLowerCase() === 'd' && !bar.outer) downloadTargets();
    else if (e.key.toLowerCase() === 'f') { e.preventDefault(); toggleFull(); }
  }
  // Keep Tab inside. The browser moves the focus itself, also through a player's own buttons; only the ends are joined.
  function trap(e: KeyboardEvent) {
    const f = [...box!.querySelectorAll<HTMLElement>('button, a[href], input, textarea, [tabindex="0"]')].filter((x) => !x.hasAttribute('disabled') && x.offsetParent !== null);
    const at = document.activeElement;
    if (!f.length) return;
    if (e.shiftKey && (at === f[0] || at === box)) { e.preventDefault(); f.at(-1)!.focus(); }
    else if (!e.shiftKey && at === f.at(-1)) { e.preventDefault(); f[0].focus(); }
  }
</script>

<svelte:document onfullscreenchange={() => (full = document.fullscreenElement === box && !!box)} />

{#if it}
  {@const k = kind(it)}
  {@const path = join(app.path, it.name)}
  <div bind:this={box} class="viewer" role="dialog" aria-modal="true" aria-label="Viewing {it.name}" tabindex="-1" onkeydown={key} in:pop={{ scale: 0.985 }} out:fade={{ out: true }}>
    <div class="title">
      <FileIcon kind={fileType(it)} />
      <span class="t trunc">{it.name}</span>
      <span class="m">{sizeText(it.size)}</span>
    </div>
    <div class="foot">
    <div class="tools">{@render bar.view.tools?.()}</div>
    {#if nav.total > 1}
      <div class="nav" role="group" aria-label="Files">
        <button class="btn" onclick={() => nav.step(-1)} data-tip="Previous file" data-kbd={stepKeys[0]} aria-label="Previous"><ChevronLeft size={16} /></button>
        {#if nav.list}<button class="btn pos" onclick={nav.list} data-tip="Show or hide the list" data-kbd="L" aria-label="{nav.pos + 1} of {nav.total}, show or hide the list">{nav.pos + 1} of {nav.total}</button>
        {:else}<span class="pos">{nav.pos + 1} of {nav.total}</span>{/if}
        <button class="btn" onclick={() => nav.step(1)} data-tip="Next file" data-kbd={stepKeys[1]} aria-label="Next"><ChevronRight size={16} /></button>
      </div>
    {/if}
    </div>
    <div class="acts">
      <button class="btn" onclick={downloadTargets} data-tip="Download" data-kbd="D" aria-label="Download"><Download size={16} /></button>
      <button class="btn wide" onclick={copyLinks} data-tip="Copy link" aria-label="Copy link"><Link size={16} /></button>
      <!-- A video has its own, which fills the screen with the picture alone. -->
      {#if !bar.view.ownFull}<button class="btn wide" onclick={toggleFull} aria-pressed={full} data-tip={full ? 'Leave full screen' : 'Full screen'} data-kbd="F" aria-label={full ? 'Leave full screen' : 'Full screen'}>{#if full}<Minimize size={16} />{:else}<Maximize size={16} />{/if}</button>{/if}
      <button class="btn" onclick={close} data-tip="Close" data-kbd="Esc" aria-label="Close"><X size={16} /></button>
    </div>
    <div class="stage">
      <!-- From one video to the next the player stays, so full screen stays too. -->
      {#key k === 'video' ? k : path}<FileView file={{ name: it.name, size: it.size, url: fileUrl(path), kind: k, path, modified: it.modified }} onStep={nav.step} onClose={close} />{/key}
    </div>
  </div>
{/if}

<style>
  .viewer { position: fixed; inset: 0; z-index: 80; background: var(--bg); display: grid; grid-template: 'title tools nav acts' 48px 'stage stage stage stage' minmax(0, 1fr) / minmax(0, 1fr) auto auto auto; }
  .title { grid-area: title; display: flex; align-items: center; gap: 10px; min-width: 0; padding-left: 16px; }
  .t { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .m, .pos { color: var(--text3); font-size: 12.5px; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .tools, .nav, .acts { display: flex; align-items: center; gap: 2px; padding: 0 8px; }
  .foot { display: contents; }
  .tools { grid-area: tools; }
  .nav { grid-area: nav; }
  .pos { min-width: 52px; text-align: center; }
  .acts { grid-area: acts; }
  .foot:has(.nav, .btn) + .acts, .tools:not(:empty) + .nav { border-left: 1px solid var(--line2); height: 20px; align-self: center; }
  .stage { grid-area: stage; position: relative; min-width: 0; min-height: 0; border-top: 1px solid var(--line); overflow: hidden; }
  @media (max-width: 760px) { .tools :global(.txt) { display: none; } }
  .tools :global(.btn[aria-pressed='true']) { background: var(--accent-soft); color: var(--text); }
  /* Phones: the file's own buttons and the steps move to the bottom, where the thumb is. */
  @media (max-width: 760px) {
    .viewer { grid-template: 'title acts' 52px 'stage stage' minmax(0, 1fr) 'foot foot' auto / minmax(0, 1fr) auto; }
    .viewer :global(.btn) { min-width: 44px; height: 44px; }
    .foot { grid-area: foot; display: flex; flex-direction: row-reverse; justify-content: space-between; border-top: 1px solid var(--line); padding: 4px 4px calc(4px + env(safe-area-inset-bottom)); min-width: 0; }
    .foot:not(:has(.nav, .btn)) { display: none; }
    .tools { min-width: 0; overflow-x: auto; scrollbar-width: none; padding: 0; }
    .tools:empty { display: none; }
    .foot:not(:has(.tools > *)) { justify-content: center; }
    .nav { padding: 0; }
    .foot:has(.nav, .btn) + .acts, .tools:not(:empty) + .nav { border: 0; height: auto; }
    .wide { display: none; }
    .title { padding-left: 12px; }
  }
</style>
