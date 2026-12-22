<script lang="ts">
  // Word documents, drawn by docx-preview (Apache-2.0). They live in a shadow root, so their styles can't touch the app,
  // and whatever could run code or call out is taken away before it is shown.
  import { renderAsync } from 'docx-preview';
  import type { ViewFile } from './bar.svelte';

  let { file, onFail }: { file: ViewFile; onFail: (e: unknown) => void } = $props();
  let host = $state<HTMLDivElement>();
  let ready = $state(false);

  $effect(() => {
    if (!host) return;
    if (file.size > 50_000_000) return onFail(new Error('This document is too big to show here.'));
    const ctl = new AbortController();
    const root = host.shadowRoot ?? host.attachShadow({ mode: 'open' });
    const style = document.createElement('div');
    const body = document.createElement('div');
    (async () => {
      const r = await fetch(file.url, { signal: ctl.signal });
      if (!r.ok) throw new Error(`The server answered ${r.status}.`);
      await renderAsync(await r.blob(), body, style, { renderAltChunks: false, useBase64URL: true, ignoreLastRenderedPageBreak: false });
      for (const e of body.querySelectorAll('*')) {
        if (e.matches('script, iframe, object, embed, link, base, form')) { e.remove(); continue; }
        for (const a of [...e.attributes]) if (a.name.startsWith('on')) e.removeAttribute(a.name);
        if (e instanceof HTMLImageElement && !/^(data:image\/|blob:)/i.test(e.src)) e.removeAttribute('src');
        if (e instanceof HTMLAnchorElement) {
          const h = e.getAttribute('href') ?? '';
          if (/^(https?|mailto):/i.test(h)) Object.assign(e, { target: '_blank', rel: 'noopener noreferrer' });
          else if (!h.startsWith('#')) e.removeAttribute('href');
        }
      }
      if (ctl.signal.aborted) return;
      const own = document.createElement('style');
      own.textContent = `.docx-wrapper{background:none!important;padding:24px 16px!important}.docx-wrapper>section.docx{box-shadow:0 1px 8px rgba(0,0,0,.4)!important;margin-bottom:24px!important;color:#111}@media(max-width:900px){.docx-wrapper>section.docx{width:auto!important;min-height:0!important;padding:24px 18px!important;max-width:100%;box-sizing:border-box}.docx-wrapper img,.docx-wrapper table{max-width:100%}}`;
      root.replaceChildren(style, own, body);
      ready = true;
    })().catch((e) => e.name !== 'AbortError' && onFail(new Error('The document is damaged, or it isn’t really a Word file.')));
    return () => ctl.abort();
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex (so the keyboard can scroll it) -->
<div class="doc" tabindex="0" role="region" aria-label="Document" aria-busy={!ready}><div bind:this={host}></div></div>

<style>
  .doc { height: 100%; overflow: auto; background: var(--surface); }
</style>
