<script lang="ts">
  // Text, code (highlight.js, BSD-3), Markdown (markdown-it, MIT) and tables (CSV). Whole UTF-8 files can be edited.
  import { WrapText, Code, Hash, Pencil, Save, Check } from '@lucide/svelte';
  import { blake3 } from 'hash-wasm';
  import { app } from '../lib/state.svelte';
  import { fileUrl, shareId } from '../lib/api';
  import { sizeText } from '../lib/format';
  import { useView, head, decode, isUtf8, type ViewFile } from './bar.svelte';
  import Editor from './Editor.svelte';
  import { codeLines, markdown, parseCsv } from './text';

  let { file, onFail }: { file: ViewFile; onFail: (e: unknown) => void } = $props();

  const STEP = 1_000_000; // decimal, so the note reads a round "1 MB"
  const MAX_ROWS = 5000;
  let limit = $state(STEP);
  let got = $state.raw<{ body: string; total: number; read: number; bytes: Uint8Array } | null>(null);
  let busy = $state(false);

  const shape = $derived(/\.(md|markdown)$/i.test(file.name) ? 'md' : /\.(csv|tsv)$/i.test(file.name) ? 'csv' : 'code');
  let source = $state(false);
  let wrap = $state(localStorage.getItem('rcp.wrap') !== '0');
  const plain = $derived(source || shape === 'code');

  $effect(() => {
    const ctl = new AbortController();
    const n = limit;
    busy = true;
    (file.size === 0 ? Promise.resolve({ bytes: new Uint8Array(), total: 0 }) : head(file.url, n, ctl.signal))
      .then(({ bytes, total }) => {
        const body = decode(bytes, bytes.length >= total);
        if (body === null) throw new Error('This isn’t a text file, whatever its name says.');
        got = { body, total, read: bytes.length, bytes };
      })
      .catch((e) => e.name !== 'AbortError' && !base && onFail(e))
      .finally(() => (busy = false));
    return () => ctl.abort();
  });

  const cut = $derived(got !== null && got.read < got.total);
  const blocks = $derived(got && plain ? codeLines(got.body, file.name, cut) : []);
  const digits = $derived(String(blocks.reduce((a, b) => a + b.count, 0)).length);
  const html = $derived(got && !plain && shape === 'md' ? markdown(got.body, file.path, fileUrl) : '');
  const table = $derived(got && !plain && shape === 'csv' ? parseCsv(got.body, /\.tsv$/i.test(file.name), MAX_ROWS) : null);

  // ----- editing -----
  /** Set while editing: the hash of the file as it was opened. */
  let base = $state('');
  let editor = $state<ReturnType<typeof Editor>>();
  const may = $derived(!!file.path && !shareId && !!app.info?.features.includes('edit') && app.perms.write && app.perms.delete);
  const whyNot = $derived(got && cut ? `Only files up to ${sizeText(STEP)} can be edited here` : got && !isUtf8(got.bytes) ? 'This file uses an older text encoding, so it can’t be edited here' : '');
  async function edit() {
    if (!got || whyNot || base) return;
    base = await blake3(got.bytes);
  }
  function saved(text: string) {
    const bytes = new TextEncoder().encode(text);
    got = { body: decode(bytes, true) ?? '', total: bytes.length, read: bytes.length, bytes };
  }
  const done = () => (base = '');
  /** The text with the hidden mark some Windows programs put in front; the decoder drops it. */
  const raw = () => new TextDecoder('utf-8', { ignoreBOM: true }).decode(got!.bytes);

  function toggleWrap() {
    wrap = !wrap;
    localStorage.setItem('rcp.wrap', wrap ? '1' : '0');
  }
  function key(e: KeyboardEvent): boolean {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's' && base) return void editor?.save(), true;
    if (base) {
      if (e.key !== 'Escape') return false;
      editor?.leave(done);
      return true;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return false;
    if (e.key.toLowerCase() === 'w' && plain) toggleWrap();
    else if (e.key.toLowerCase() === 's' && shape !== 'code') source = !source;
    else if (e.key.toLowerCase() === 'e' && may) void edit();
    else return false;
    return true;
  }
  useView(() => ({ tools, key, busy: !!base, hold: base ? (go: () => void) => editor?.leave(() => { base = ''; queueMicrotask(go); }) : undefined }));
  let area = $state<HTMLDivElement>();
  // Ready to scroll with the keys at once.
  $effect(() => {
    if (got && area && document.activeElement?.matches('.viewer')) area.focus({ preventScroll: true });
  });
</script>

{#snippet tools()}
  {#if base && editor}
    <button class="btn primary save" onclick={() => editor?.save()} disabled={!editor.now.dirty || editor.now.busy} data-tip="Save. The version before stays in the trash for 30 days" data-kbd="Ctrl S">{#if editor.now.dirty || editor.now.busy}<Save size={16} />{editor.now.busy ? 'Saving…' : 'Save'}{:else}<Check size={16} />Saved{/if}</button>
    <button class="btn" onclick={() => editor?.leave(done)} data-tip="Back to reading" data-kbd="Esc">Done</button>
    <button class="btn" aria-pressed={wrap} onclick={toggleWrap} data-tip={wrap ? 'Long lines break. Click to keep them on one line' : 'Break long lines'} aria-label="Break long lines"><WrapText size={16} /></button>
  {:else}
  {#if may && got}<button class="btn" aria-disabled={!!whyNot} onclick={edit} data-tip={whyNot || 'Change this text'} data-kbd={whyNot ? undefined : 'E'}><Pencil size={16} />Edit</button>{/if}
  {#if shape !== 'code'}<button class="btn" aria-pressed={source} onclick={() => (source = !source)} data-tip="Show the text as it is in the file" data-kbd="S"><Code size={16} />Source</button>{/if}
  {#if plain}<button class="btn" aria-pressed={wrap} onclick={toggleWrap} data-tip={wrap ? 'Long lines break. Click to keep them on one line' : 'Break long lines'} data-kbd="W" aria-label="Break long lines"><WrapText size={16} /></button>{/if}
  {/if}
{/snippet}

{#if got && base}
  <Editor bind:this={editor} path={file.path} name={file.name} body={raw()} {base} {wrap} onSaved={saved} onDone={done} />
{:else if got}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (so the keyboard can scroll it) -->
  <div bind:this={area} class="text" tabindex="0" role="region" aria-label="Contents of {file.name}">
    {#if !got.body}
      <p class="empty">This file is empty.</p>
    {:else if html}
      <!-- eslint-disable-next-line svelte/no-at-html-tags (markdown-it with HTML switched off) -->
      <article class="md">{@html html}</article>
    {:else if table}
      <table>
        <thead><tr><th class="no" aria-label="Row"><Hash size={12} /></th>{#each table.head as c, i (i)}<th>{c}</th>{/each}</tr></thead>
        <tbody>{#each table.rows as r, i (i)}<tr><td class="no">{i + 1}</td>{#each table.head as _, c (c)}<td class:num={table.num[c]}>{r[c] ?? ''}</td>{/each}</tr>{/each}</tbody>
      </table>
      {#if table.more}<p class="empty">Showing the first {MAX_ROWS.toLocaleString()} rows. Download the file for the rest.</p>{/if}
    {:else}
      <pre class="code" class:wrap style:--no="{digits}ch">{#each blocks as b (b.from)}<div class="blk" style:contain-intrinsic-height="auto {b.count * 21}px">{@html b.html}</div>{/each}</pre>
    {/if}
  </div>
  {#if cut}
    <div class="note"><span>Showing the first {sizeText(got.read)} of {sizeText(got.total)}.</span><button class="btn" disabled={busy} onclick={() => (limit += STEP * 2)}>{busy ? 'Loading…' : 'Show more'}</button></div>
  {/if}
{/if}

<style>
  .text { height: 100%; overflow: auto; color: var(--text2); }
  .text:focus-visible { outline-offset: -2px; }
  .text:has(+ .note) { height: calc(100% - 44px); }
  .empty { text-align: center; color: var(--text3); padding: 24px; margin: 0; }
  .note { height: 44px; display: flex; align-items: center; justify-content: center; gap: 12px; font-size: 12.5px; color: var(--text2); background: var(--surface); border-top: 1px solid var(--line); }

  .code { margin: 0; padding: 16px 0 32px; font: 13px/21px ui-monospace, 'Cascadia Mono', Consolas, monospace; tab-size: 4; width: max-content; min-width: 100%; }
  .code.wrap { width: auto; }
  .blk { content-visibility: auto; }
  .code :global(.ln) { display: block; min-height: 21px; position: relative; padding: 0 24px 0 calc(var(--no) + 40px); white-space: pre; }
  .code.wrap :global(.ln) { white-space: pre-wrap; overflow-wrap: anywhere; }
  .code :global(.ln::before) { content: attr(data-n); position: absolute; left: 0; width: calc(var(--no) + 20px); text-align: right; color: var(--text3); opacity: 0.75; }
  .code :global(.ln:hover) { background: var(--hover); }
  /* Quiet colours: they come from the theme, so every theme fits. */
  .code :global(.hljs-comment), .code :global(.hljs-quote) { color: var(--text3); font-style: italic; }
  .code :global(.hljs-keyword), .code :global(.hljs-selector-tag), .code :global(.hljs-built_in), .code :global(.hljs-tag), .code :global(.hljs-meta) { color: var(--syn-key); }
  .code :global(.hljs-string), .code :global(.hljs-regexp), .code :global(.hljs-addition), .code :global(.hljs-link) { color: var(--ok); }
  .code :global(.hljs-number), .code :global(.hljs-literal), .code :global(.hljs-symbol), .code :global(.hljs-variable) { color: var(--warn); }
  .code :global(.hljs-title), .code :global(.hljs-name), .code :global(.hljs-section), .code :global(.hljs-attr), .code :global(.hljs-attribute), .code :global(.hljs-type) { color: var(--text); font-weight: 600; }
  .code :global(.hljs-deletion) { color: var(--danger); }
  .text { --syn-key: color-mix(in srgb, var(--accent) 72%, var(--text)); }

  table { border-collapse: separate; border-spacing: 0; font-size: 13px; font-variant-numeric: tabular-nums; }
  th, td { padding: 6px 16px; text-align: left; border-bottom: 1px solid var(--line); white-space: nowrap; max-width: 480px; overflow: hidden; text-overflow: ellipsis; }
  th { position: sticky; top: 0; background: var(--surface); color: var(--text); font-weight: 600; border-bottom-color: var(--line2); z-index: 1; }
  /* The last column takes the rest, so the lines reach the edge. */
  table { min-width: 100%; }
  :is(th, td):last-child { width: 100%; }
  td.num { text-align: right; }
  .no { color: var(--text3); text-align: right; }
  tbody tr:hover td { background: var(--hover); }

  .md { max-width: 760px; margin: 0 auto; padding: 32px 24px 64px; font-size: 15px; line-height: 1.65; overflow-wrap: anywhere; }
  .md :global(:is(h1, h2, h3, h4, h5, h6)) { color: var(--text); line-height: 1.3; margin: 1.6em 0 0.5em; }
  .md :global(> :first-child) { margin-top: 0; }
  .md :global(h1) { font-size: 26px; }
  .md :global(h2) { font-size: 20px; }
  .md :global(h3) { font-size: 17px; }
  .md :global(:is(h4, h5, h6)) { font-size: 15px; }
  .md :global(a) { color: var(--syn-key); text-underline-offset: 2px; }
  .md :global(a:hover) { color: var(--text); }
  .md :global(img) { max-width: 100%; border-radius: var(--r3); }
  .md :global(code) { font: 13px ui-monospace, 'Cascadia Mono', Consolas, monospace; background: var(--raise); padding: 2px 5px; border-radius: var(--r1); }
  .md :global(pre) { background: var(--raise); border: 1px solid var(--line); border-radius: var(--r3); padding: 12px 16px; overflow: auto; line-height: 1.6; }
  .md :global(pre code) { background: none; padding: 0; }
  .md :global(blockquote) { margin: 1em 0; padding-left: 16px; border-left: 2px solid var(--line2); color: var(--text3); }
  .md :global(hr) { border: 0; border-top: 1px solid var(--line2); margin: 2em 0; }
  .md :global(table) { display: block; overflow-x: auto; min-width: 0; font-size: 14px; border-spacing: 0; }
  .md :global(:is(th, td)) { width: auto; padding: 6px 16px 6px 0; text-align: left; border-bottom: 1px solid var(--line); }
  .md :global(th) { color: var(--text); font-weight: 600; border-bottom-color: var(--line2); }
</style>
