<script lang="ts">
  // PDF.js by Mozilla (Apache-2.0). The same on every device: phones don't show PDFs inside a page by themselves.
  import { Minus, Plus, Search, ChevronUp, ChevronDown, X, Lock, MoveHorizontal } from '@lucide/svelte';
  import { getDocument, GlobalWorkerOptions, version, PasswordResponses, type PDFDocumentProxy } from 'pdfjs-dist/legacy/build/pdf.min.mjs';
  import worker from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url';
  import { EventBus, PDFViewer, PDFLinkService, PDFFindController, LinkTarget } from 'pdfjs-dist/legacy/web/pdf_viewer.mjs';
  import 'pdfjs-dist/legacy/web/pdf_viewer.css';
  import { useView, type ViewFile } from './bar.svelte';

  let { file, onFail }: { file: ViewFile; onFail: (e: unknown) => void } = $props();
  GlobalWorkerOptions.workerSrc = worker;
  const files = `${import.meta.env.BASE_URL}assets/pdfjs-${version}/`;

  let box = $state<HTMLDivElement>();
  let pages = $state(0);
  let page = $state(1);
  let scale = $state(1);
  let fitted = $state(true);
  let ready = $state(false);
  let ask = $state<{ wrong: boolean; send: (p: string) => void } | null>(null);
  let pw = $state('');
  let finding = $state(false);
  let query = $state('');
  let hits = $state<{ at: number; all: number } | null>(null);
  let notFound = $state(false);
  let input = $state<HTMLInputElement>();
  let viewer: PDFViewer | null = null;
  let bus: EventBus | null = null;

  /** One page as wide as the window, but on a big screen not wider than is good to read. */
  const fit = () => {
    if (!viewer || !box) return;
    viewer.currentScaleValue = 'page-width';
    if (viewer.currentScale > 1.1) viewer.currentScaleValue = '1.1';
    fitted = true;
  };

  $effect(() => {
    if (!box) return;
    let gone = false;
    let doc: PDFDocumentProxy | null = null;
    bus = new EventBus();
    const links = new PDFLinkService({ eventBus: bus, externalLinkTarget: LinkTarget.BLANK, externalLinkRel: 'noopener noreferrer nofollow' });
    const find = new PDFFindController({ eventBus: bus, linkService: links });
    viewer = new PDFViewer({ container: box, eventBus: bus, linkService: links, findController: find, annotationMode: 1, removePageBorders: true });
    links.setViewer(viewer);
    bus.on('pagesinit', () => { fit(); ready = true; box?.focus({ preventScroll: true }); });
    bus.on('pagechanging', (e: { pageNumber: number }) => (page = e.pageNumber));
    bus.on('scalechanging', (e: { scale: number }) => (scale = e.scale));
    const count = (e: { matchesCount: { current: number; total: number } }) => (hits = { at: e.matchesCount.current, all: e.matchesCount.total });
    bus.on('updatefindmatchescount', count);
    bus.on('updatefindcontrolstate', (e: { state: number; matchesCount: { current: number; total: number } }) => {
      notFound = e.state === 1;
      count(e);
    });
    const task = getDocument({
      url: file.url, cMapUrl: files + 'cmaps/', cMapPacked: true, standardFontDataUrl: files + 'standard_fonts/', wasmUrl: files + 'wasm/', iccUrl: files + 'iccs/',
    });
    task.onPassword = (send: (p: string) => void, why: number) => {
      pw = '';
      ask = { wrong: why === PasswordResponses.INCORRECT_PASSWORD, send };
    };
    task.promise.then(
      (d: PDFDocumentProxy) => {
        if (gone) return;
        doc = d;
        ask = null;
        pages = d.numPages;
        links.setDocument(d, null);
        viewer!.setDocument(d);
      },
      (e: Error) => !gone && onFail(e.name === 'InvalidPDFException' ? new Error('The file is damaged, or it isn’t really a PDF.') : e),
    );
    const size = new ResizeObserver(() => fitted && doc && fit());
    size.observe(box);
    return () => {
      gone = true;
      size.disconnect();
      viewer?.setDocument(null);
      viewer = null;
      void task.destroy();
    };
  });

  function search(again = false, back = false) {
    bus?.dispatch('find', { source: window, type: again ? 'again' : '', query, caseSensitive: false, entireWord: false, highlightAll: true, findPrevious: back, matchDiacritics: false });
  }
  function openFind() {
    finding = true;
    queueMicrotask(() => { input?.focus(); input?.select(); });
  }
  function closeFind() {
    finding = false;
    bus?.dispatch('findbarclose', { source: window });
    box?.focus({ preventScroll: true });
  }
  const grow = (d: number) => {
    if (d > 0) viewer?.increaseScale(); else viewer?.decreaseScale();
    fitted = false;
  };
  function jump(e: Event) {
    const f = e.currentTarget as HTMLInputElement;
    const n = parseInt(f.value, 10);
    if (viewer && n >= 1 && n <= pages) viewer.currentPageNumber = n;
    f.value = String(page);
  }
  function key(e: KeyboardEvent): boolean {
    const t = e.target as HTMLElement;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') { openFind(); return true; }
    if (e.key === 'Escape' && finding) { closeFind(); return true; }
    if (t === input && e.key === 'Enter') { search(true, e.shiftKey); return true; }
    if (t.matches('.pg') && e.key === 'Enter') { t.blur(); box?.focus({ preventScroll: true }); return true; }
    if (t.matches('input') || e.ctrlKey || e.metaKey || e.altKey) return false;
    if (e.key === '+' || e.key === '=') grow(1);
    else if (e.key === '-') grow(-1);
    else if (e.key === '0') fit();
    else if (e.key === '/') openFind();
    else return false;
    return true;
  }
  useView(() => ({ tools, key }));
</script>

{#snippet tools()}
  {#if ready}
    <label class="page"><span class="w">Page</span> <input class="pg" inputmode="numeric" value={page} onchange={jump} onfocus={(e) => e.currentTarget.select()} aria-label="Page number" style:width="{String(pages).length + 3}ch" /> of {pages}</label>
    <button class="btn" onclick={() => grow(-1)} data-tip="Zoom out" data-kbd="−" aria-label="Zoom out"><Minus size={16} /></button>
    <span class="pct">{Math.round(scale * 100)} %</span>
    <button class="btn" onclick={() => grow(1)} data-tip="Zoom in" data-kbd="+" aria-label="Zoom in"><Plus size={16} /></button>
    <button class="btn fit" aria-pressed={fitted} onclick={fit} data-tip="Fit to window" data-kbd="0" aria-label="Fit to window"><MoveHorizontal size={16} /></button>
    <button class="btn" aria-pressed={finding} onclick={() => (finding ? closeFind() : openFind())} data-tip="Find in this PDF" data-kbd="Ctrl F" aria-label="Find in this PDF"><Search size={16} /></button>
  {/if}
{/snippet}

<div class="wrap">
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (so the keyboard can scroll it) -->
  <div bind:this={box} class="pages" tabindex="0" role="region" aria-label="PDF pages"><div class="pdfViewer"></div></div>
  {#if finding}
    <div class="find card" role="search">
      <input bind:this={input} bind:value={query} oninput={() => search()} placeholder="Find in this PDF" aria-label="Find in this PDF" autocomplete="off" spellcheck="false" />
      <span class="n" aria-live="polite">{!query ? '' : notFound ? 'Not found' : hits?.all ? `${hits.at} of ${hits.all}` : ''}</span>
      <button class="btn sm" onclick={() => search(true, true)} data-tip="Previous match" data-kbd="Shift Enter" aria-label="Previous match"><ChevronUp size={16} /></button>
      <button class="btn sm" onclick={() => search(true)} data-tip="Next match" data-kbd="Enter" aria-label="Next match"><ChevronDown size={16} /></button>
      <button class="btn sm" onclick={closeFind} data-tip="Close" data-kbd="Esc" aria-label="Close search"><X size={16} /></button>
    </div>
  {/if}
  {#if ask}
    <form class="ask" onsubmit={(e) => { e.preventDefault(); ask?.send(pw); }}>
      <Lock size={40} strokeWidth={1.25} />
      <h3>This PDF needs a password</h3>
      <input class="field" type="password" bind:value={pw} {@attach (e) => e.focus()} autocomplete="off" aria-label="Password of this PDF" aria-invalid={ask.wrong} />
      {#if ask.wrong}<p role="alert">That password isn’t right.</p>{/if}
      <button class="btn primary" disabled={!pw}>Open</button>
    </form>
  {:else if !ready}<div class="ask"><span class="spin" role="status" aria-label="Loading"></span></div>{/if}
</div>

<style>
  .wrap { position: absolute; inset: 0; background: var(--surface); }
  .pages { position: absolute; inset: 0; overflow: auto; }
  .pages:focus-visible { outline-offset: -2px; }
  .pages :global(.pdfViewer .page) { margin: 16px auto; box-shadow: 0 1px 6px rgba(0, 0, 0, 0.35); }
  .page { display: flex; align-items: center; gap: 6px; font-size: 12.5px; color: var(--text2); white-space: nowrap; margin: 0 8px; font-variant-numeric: tabular-nums; }
  input { background: var(--bg); border: 1px solid var(--line2); border-radius: var(--r2); height: 28px; }
  input:hover { border-color: var(--text3); }
  input:focus { border-color: var(--accent); }
  .pg { text-align: center; }
  .pct { font-size: 12.5px; color: var(--text2); min-width: 44px; text-align: center; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .find { position: absolute; top: 12px; right: 24px; display: flex; align-items: center; gap: 2px; padding: 6px; z-index: 5; max-width: calc(100% - 24px); }
  .find input { width: 220px; min-width: 0; padding: 0 10px; }
  .n { min-width: 72px; text-align: center; font-size: 12.5px; color: var(--text2); white-space: nowrap; }
  .ask { position: absolute; inset: 0; display: grid; place-content: center; justify-items: center; gap: 10px; background: var(--bg); color: var(--text3); }
  .ask h3 { margin: 0; font-size: 15px; color: var(--text); }
  .ask p { margin: 0; color: var(--danger); font-size: 12.5px; }
  .field { width: 260px; height: 36px; padding: 0 12px; color: var(--text); }
  .spin { width: 24px; height: 24px; border-radius: 50%; border: 2px solid var(--line2); border-top-color: var(--accent); animation: spin 0.8s linear infinite, show 0.1s 0.2s backwards; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @keyframes show { from { opacity: 0; } }
  @media (max-width: 760px) {
    .pct, .w, .fit { display: none; }
    .page { margin: 0 4px; }
    .find { left: 12px; right: 12px; }
    .find input { flex: 1; font-size: 16px; }
    .pg, .field { font-size: 16px; height: 36px; }
  }
</style>
