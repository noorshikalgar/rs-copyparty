<script lang="ts">
  // Editing a text file. A plain text box on purpose: it does what people expect everywhere, also on a phone.
  // Nothing typed is lost by a slip: leaving asks, a failed save keeps the text, and the server keeps the version before.
  import { CircleAlert, TriangleAlert } from '@lucide/svelte';
  import { untrack } from 'svelte';
  import { post, ApiError } from '../lib/api';
  import { refresh } from '../lib/state.svelte';
  import { copyText } from '../lib/clipboard';
  import { toast } from '../lib/layers.svelte';

  let { path, name, body, base, wrap, onSaved, onDone }: {
    path: string; name: string; body: string;
    /** BLAKE3 of the file this text came from. */
    base: string;
    wrap: boolean;
    onSaved: (text: string) => void;
    onDone: () => void;
  } = $props();

  // A text box only knows \n. The file keeps the line ends (and the hidden mark at the start) it had.
  const eol = untrack(() => { const n = body.split('\n').length - 1, rn = body.split('\r\n').length - 1; return !n && body.includes('\r') ? '\r' : rn > n / 2 ? '\r\n' : '\n'; });
  const plain = (s: string) => s.replace(/\r\n?/g, '\n');
  const mark = untrack(() => (body.startsWith('\ufeff') ? '\ufeff' : ''));
  let text = $state(untrack(() => plain(body.slice(mark.length))));
  let saved = $state(untrack(() => text));
  let hash = untrack(() => base);
  let busy = $state(false);
  let trouble = $state.raw<{ text: string; changed?: boolean } | null>(null);
  let leaving = $state.raw<(() => void) | null>(null);
  let area = $state<HTMLTextAreaElement>();
  const dirty = $derived(text !== saved);
  /** What one Tab adds: what the file uses already. */
  const tab = untrack(() => (/^\t/m.test(text) ? '\t' : ' '.repeat(/^( {2,8})\S/m.exec(text)?.[1].length ?? 2)));

  export const now = {
    get dirty() { return dirty; },
    get busy() { return busy; },
  };
  export async function save(force = false): Promise<boolean> {
    if (busy) return false;
    if (!dirty && !force) return true;
    busy = true;
    const typed = text;
    const out = mark + (eol === '\n' ? typed : typed.replaceAll('\n', eol));
    try {
      hash = (await post<{ hash: string }>('/api/save', { path, text: out, base: force ? undefined : hash })).hash;
      saved = typed;
      trouble = null;
      onSaved(out);
      void refresh();
      return true;
    } catch (e) {
      const err = e as ApiError;
      leaving = null;
      trouble =
        err.code === 'changed' ? { changed: true, text: 'Someone changed this file while you were editing.' }
        : err.status === 404 ? { text: 'Not saved: this file was moved or deleted while you were editing.' }
        : { text: `Not saved. ${err.message}` };
      return false;
    } finally {
      busy = false;
    }
  }
  /** Leave the file, or only the editor. Asks first when something would be lost. */
  export function leave(go: () => void) {
    if (!dirty && !busy) return go();
    leaving = go;
    setTimeout(() => document.querySelector<HTMLElement>('.viewer [data-stay]')?.focus());
  }
  function stay() {
    leaving = null;
    area?.focus();
  }
  async function saveAndGo() {
    const go = leaving;
    if (await save()) go?.();
  }

  $effect(() => {
    area?.focus();
    area?.setSelectionRange(0, 0);
    if (area) area.scrollTop = 0;
  });
  function key(e: KeyboardEvent) {
    const mod = e.ctrlKey || e.metaKey;
    if (e.key === 'Tab' && !e.shiftKey && !mod && !e.altKey) {
      e.preventDefault();
      e.stopPropagation();
      // The old command is the only one that keeps the browser's own undo.
      if (!document.execCommand('insertText', false, tab)) area!.setRangeText(tab, area!.selectionStart, area!.selectionEnd, 'end');
      text = area!.value;
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      leave(onDone);
    }
  }
  function warn(e: BeforeUnloadEvent) {
    if (dirty) e.preventDefault();
  }
  async function copyMine() {
    if (await copyText(text)) toast('Your text is copied', { icon: CircleAlert, kind: 'ok' });
  }
</script>

<svelte:window onbeforeunload={warn} />

<div class="ed">
  <textarea bind:this={area} bind:value={text} class:wrap onkeydown={key} aria-label="Text of {name}" spellcheck="false" autocapitalize="off" autocomplete="off" wrap={wrap ? 'soft' : 'off'}></textarea>
  {#if leaving}
    <div class="note" role="alertdialog" aria-label="Unsaved changes" tabindex="-1" onkeydown={(e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); stay(); } }}>
      <TriangleAlert size={16} /><span><b>Your changes aren’t saved.</b></span>
      <span class="btns">
        <button class="btn" data-stay onclick={stay} disabled={busy}>Keep editing</button>
        <button class="btn danger" onclick={() => { const go = leaving; saved = text; leaving = null; go?.(); }} disabled={busy}>Discard</button>
        <button class="btn primary" onclick={saveAndGo} disabled={busy}>{busy ? 'Saving…' : 'Save'}</button>
      </span>
    </div>
  {:else if trouble}
    <div class="note" role="alert">
      <CircleAlert size={16} /><span><b>{trouble.text}</b>{#if trouble.changed} Saving anyway puts the other version in the trash.{/if}</span>
      <span class="btns">
        <button class="btn" onclick={copyMine}>Copy my text</button>
        {#if trouble.changed}<button class="btn" onclick={() => { trouble = null; area?.focus(); }}>Not now</button>{/if}
        <button class="btn primary" onclick={() => save(trouble?.changed)} disabled={busy}>{busy ? 'Saving…' : trouble.changed ? 'Save mine anyway' : 'Try again'}</button>
      </span>
    </div>
  {/if}
</div>

<style>
  .ed { height: 100%; display: flex; flex-direction: column; }
  textarea { flex: 1; min-height: 0; width: 100%; border: 0; border-radius: 0; resize: none; background: var(--surface); color: var(--text); padding: 16px 24px 32px; font: 13px/21px ui-monospace, 'Cascadia Mono', Consolas, monospace; tab-size: 4; caret-color: var(--accent); }
  textarea.wrap { overflow-wrap: anywhere; }
  textarea:focus { outline: none; }
  /* Smaller letters make an iPhone zoom in. */
  @media (pointer: coarse) { textarea { font-size: 16px; line-height: 24px; padding: 12px 16px 24px; } }
  .note { flex: none; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 8px 8px 8px 16px; font-size: 13.5px; color: var(--text2); background: var(--raise); border-top: 1px solid var(--line2); outline: none; }
  .note :global(> svg) { color: var(--warn); flex: none; }
  .note b { color: var(--text); font-weight: 600; }
  .btns { display: flex; gap: 8px; margin-left: auto; }
  @media (pointer: coarse) { .btns .btn { height: 44px; } }
</style>
