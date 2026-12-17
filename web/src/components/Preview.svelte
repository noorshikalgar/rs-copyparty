<script lang="ts">
  import { X, Download, Link, ChevronLeft, ChevronRight, FileQuestion, ImageOff } from '@lucide/svelte';
  import { app } from '../lib/state.svelte';
  import { preview } from '../lib/layers.svelte';
  import { fileUrl, join } from '../lib/api';
  import { kind, sizeText, playable } from '../lib/format';
  import { copyLinks, downloadTargets } from '../lib/actions';
  import { pop, fade } from '../lib/motion';
  import FileIcon from './FileIcon.svelte';

  let { onClose }: { onClose: () => void } = $props();
  let box = $state<HTMLDivElement>();

  const it = $derived(preview.index >= 0 ? app.items[preview.index] : null);
  const k = $derived(it ? kind(it) : 'file');
  const url = $derived(it ? fileUrl(join(app.path, it.name)) : '');
  // Everything you can step through with ← →: files, not folders, not audio (audio goes to the player).
  const ring = $derived(app.items.map((x, i) => [x, i] as const).filter(([x]) => x.kind === 'file' && kind(x) !== 'audio').map(([, i]) => i));
  const pos = $derived(ring.indexOf(preview.index));

  const TEXT_MAX = 256_000; // decimal, so the note reads a round "256 KB"
  let text = $state<{ body: string; total: number } | null>(null);
  let textErr = $state(false);
  let imgErr = $state(false);
  $effect(() => {
    const u = url;
    const kk = k;
    text = null;
    textErr = false;
    imgErr = false;
    if (kk !== 'text' && kk !== 'code') return;
    const ctl = new AbortController();
    fetch(u, { headers: { range: `bytes=0-${TEXT_MAX - 1}` }, signal: ctl.signal })
      .then(async (r) => {
        if (!r.ok) throw new Error();
        const total = Number(r.headers.get('content-range')?.split('/')[1] ?? r.headers.get('content-length') ?? 0);
        text = { body: new TextDecoder().decode(await r.arrayBuffer()), total };
      })
      .catch((e) => e.name !== 'AbortError' && (textErr = true));
    return () => ctl.abort();
  });

  function step(d: number) {
    if (ring.length < 2) return;
    const i = ring[(pos + d + ring.length) % ring.length];
    app.selectOnly(i);
    preview.index = i;
  }
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape' || (e.key === ' ' && !(e.target as Element).matches('video'))) { e.preventDefault(); onClose(); }
    else if (e.key === 'ArrowRight') { e.preventDefault(); step(1); }
    else if (e.key === 'ArrowLeft') { e.preventDefault(); step(-1); }
    else if (e.key.toLowerCase() === 'd' && !e.ctrlKey) downloadTargets();
    else if (e.key === 'Tab') trap(e);
  }
  // Keep Tab inside the dialog.
  function trap(e: KeyboardEvent) {
    const f = [...box!.querySelectorAll<HTMLElement>('button, video, [tabindex="0"]')].filter((x) => !x.hasAttribute('disabled'));
    if (!f.length) return;
    const i = f.indexOf(document.activeElement as HTMLElement);
    e.preventDefault();
    f[(i + (e.shiftKey ? -1 : 1) + f.length) % f.length].focus();
  }
  $effect(() => {
    if (it) queueMicrotask(() => box?.querySelector<HTMLElement>('[data-close]')?.focus());
  });
  // The dialog grows out of the row that opened it.
  const origin = $derived.by(() => {
    if (!box) return 'center';
    const r = box.getBoundingClientRect();
    return `${preview.originX - r.left}px ${preview.originY - r.top}px`;
  });
</script>

{#if it}
  <div class="scrim" onclick={onClose} role="presentation" in:fade out:fade={{ out: true }}></div>
  <div bind:this={box} class="modal card" role="dialog" aria-modal="true" aria-label="Preview of {it.name}" tabindex="-1"
    style:transform-origin={origin} in:pop out:pop={{ out: true }} onkeydown={key}>
    <div class="head">
      <FileIcon kind={k} />
      <span class="t trunc">{it.name}</span>
      <span class="m">{sizeText(it.size)}{#if ring.length > 1}&nbsp;·&nbsp;{pos + 1} of {ring.length}{/if}</span>
      <span class="grow"></span>
      <button class="btn" onclick={downloadTargets} data-tip="Download" data-kbd="D" aria-label="Download"><Download size={16} /></button>
      <button class="btn" onclick={copyLinks} data-tip="Copy link" data-kbd="Ctrl C" aria-label="Copy link"><Link size={16} /></button>
      <button class="btn" data-close onclick={onClose} data-tip="Close" data-kbd="Esc" aria-label="Close"><X size={16} /></button>
    </div>
    <div class="stage">
      {#if k === 'image' && !imgErr}
        {#key url}<img src={url} alt={it.name} onerror={() => (imgErr = true)} />{/key}
      {:else if k === 'video' && playable(k, it.name)}
        {#key url}<!-- svelte-ignore a11y_media_has_caption --><video src={url} controls autoplay preload="metadata"></video>{/key}
      {:else if k === 'pdf'}
        <iframe src={url} title={it.name}></iframe>
      {:else if (k === 'text' || k === 'code') && text}
        <!-- Focusable so keyboard users can scroll long text. -->
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <pre tabindex="0" class:cut={text.total > TEXT_MAX}>{text.body}</pre>
        {#if text.total > TEXT_MAX}<div class="note">Showing the first {sizeText(TEXT_MAX)} of {sizeText(text.total)}. Download it to see the rest.</div>{/if}
      {:else if (k === 'text' || k === 'code') && !textErr}
        <div class="msg"><span class="dots" aria-label="Loading"></span></div>
      {:else}
        <div class="msg">
          {#if imgErr}<ImageOff size={40} strokeWidth={1.25} /><h3>This image can’t be shown</h3><p>Your browser doesn’t support this format, or the file is damaged.</p>
          {:else}<FileQuestion size={40} strokeWidth={1.25} /><h3>No preview for this file type</h3><p>{sizeText(it.size)}. Download it to open it on your device.</p>{/if}
          <button class="btn primary" onclick={downloadTargets}><Download size={16} />Download</button>
        </div>
      {/if}
      {#if ring.length > 1}
        <button class="nav l" onclick={() => step(-1)} data-tip="Previous" data-kbd="←" aria-label="Previous"><ChevronLeft size={20} /></button>
        <button class="nav r" onclick={() => step(1)} data-tip="Next" data-kbd="→" aria-label="Next"><ChevronRight size={20} /></button>
      {/if}
    </div>
  </div>
{/if}

<style>
  .modal { position: fixed; left: 50%; top: 50%; translate: -50% -50%; width: min(960px, calc(100vw - 64px)); z-index: 80; overflow: hidden; display: grid; grid-template-rows: auto 1fr; }
  .head { display: flex; align-items: center; gap: 10px; padding: 8px 8px 8px 16px; border-bottom: 1px solid var(--line2); }
  .t { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .m { color: var(--text3); font-size: 12.5px; white-space: nowrap; }
  .grow { flex: 1; }
  .stage { height: min(68vh, 640px); display: grid; place-items: center; position: relative; background: var(--bg); overflow: hidden; }
  img, video { max-width: 100%; max-height: 100%; object-fit: contain; display: block; }
  iframe { width: 100%; height: 100%; border: 0; background: #fff; }
  pre { margin: 0; align-self: stretch; justify-self: stretch; padding: 24px 32px; font: 13px/1.6 ui-monospace, 'Cascadia Mono', Consolas, monospace; color: var(--text2); white-space: pre-wrap; overflow-wrap: anywhere; overflow: auto; }
  pre.cut { padding-bottom: 56px; }
  .note { position: absolute; left: 0; right: 0; bottom: 0; padding: 8px 16px; font-size: 12.5px; color: var(--text2); background: var(--raise); border-top: 1px solid var(--line2); }
  .msg { display: grid; justify-items: center; text-align: center; gap: 4px; color: var(--text2); padding: 24px; }
  .msg :global(svg) { color: var(--text3); }
  .msg h3 { margin: 8px 0 0; font-size: 15px; color: var(--text); }
  .msg p { margin: 0 0 12px; }
  .nav { position: absolute; top: 50%; translate: 0 -50%; width: 40px; height: 40px; border-radius: 50%; background: var(--raise); border: 1px solid var(--line2); display: grid; place-items: center; color: var(--text2); opacity: 0.85; }
  .nav:hover { color: var(--text); opacity: 1; }
  .nav.l { left: 16px; }
  .nav.r { right: 16px; }
  .dots { width: 24px; height: 24px; border-radius: 50%; border: 2px solid var(--line2); border-top-color: var(--accent); animation: spin 0.8s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>
