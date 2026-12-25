<script lang="ts">
  // Trash: what was deleted, from every volume you may delete from, newest first. Tick some to restore or remove them
  // together. Removing for good always asks once, in place, and names how much goes.
  import { Trash2, X, Undo2, CircleAlert, Check, RefreshCw } from '@lucide/svelte';
  import { flushSync } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { trash, toast } from '../lib/layers.svelte';
  import { loadTrash, act, type TrashItem, type TrashList } from '../lib/trash.svelte';
  import { app, go, refresh } from '../lib/state.svelte';
  import { fileType, sizeText, ago, exact } from '../lib/format';
  import { pop, fade } from '../lib/motion';
  import FileIcon from './FileIcon.svelte';

  let { onClose }: { onClose: () => void } = $props();
  let list = $state.raw<TrashList | null>(null);
  let error = $state('');
  let busy = $state(false);
  let asking = $state<TrashItem[] | null>(null);
  let shown = $state(200);
  let box = $state<HTMLDivElement>();
  let last = -1;
  const picked = new SvelteSet<string>();
  const items = $derived(list?.items ?? []);
  const chosen = $derived(items.filter((i) => picked.has(i.id)));
  const bytes = (l: TrashItem[]) => l.reduce((n, i) => n + i.size, 0);
  const count = (l: TrashItem[]) => (l.length === 1 ? '1 item' : `${l.length} items`);

  $effect(() => {
    if (!trash.open) return;
    list = null;
    asking = null;
    shown = 200;
    picked.clear();
    void load();
    queueMicrotask(() => box?.focus());
  });
  async function load() {
    error = '';
    try {
      list = await loadTrash();
      for (const id of [...picked]) if (!list.items.some((i) => i.id === id)) picked.delete(id);
    } catch (e) {
      error = (e as Error).message;
    }
  }
  function close() {
    trash.open = false;
    onClose();
  }
  function tick(i: number, e: MouseEvent) {
    const id = items[i].id;
    if (e.shiftKey && last >= 0) for (let k = Math.min(i, last); k <= Math.max(i, last); k++) picked.add(items[k].id);
    else if (!picked.delete(id)) picked.add(id);
    last = i;
    asking = null;
  }
  /** The safe button gets the focus; the one that was clicked is gone. */
  function ask(l: TrashItem[]) {
    flushSync(() => (asking = l));
    box?.querySelector<HTMLElement>('[data-cancel]')?.focus();
  }
  async function run(what: 'restore' | 'purge', l: TrashItem[]) {
    if (busy) return;
    busy = true;
    error = '';
    try {
      await act(what, l);
      asking = null;
      last = -1;
      if (what === 'restore') {
        const to = l[0].from;
        void refresh(undefined, false);
        toast(`Restored ${l.length === 1 ? l[0].name : count(l)}`, {
          icon: Undo2, kind: 'ok',
          ...(l.every((i) => i.from === to) && to !== app.path ? { action: { label: 'Open folder', run: () => { trash.open = false; void go(to, l.length === 1 ? { focus: l[0].name } : undefined); } } } : {}),
        });
      } else toast(`Removed ${l.length === 1 ? l[0].name : count(l)} for good`, { icon: Trash2, kind: 'ok' });
    } catch (e) {
      error = (e as Error).message;
    }
    const kept = error;
    await load();
    error ||= kept;
    busy = false;
    box?.focus();
  }
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape') { e.preventDefault(); if (asking) asking = null; else if (picked.size) picked.clear(); else return close(); box?.focus(); }
    else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a') { e.preventDefault(); items.forEach((i) => picked.add(i.id)); }
    else if (e.key === 'Tab' && box) {
      const f = [...box.querySelectorAll<HTMLElement>('button:not(:disabled)')];
      const i = f.indexOf(document.activeElement as HTMLElement);
      if (e.shiftKey && i <= 0) { e.preventDefault(); f.at(-1)?.focus(); }
      else if (!e.shiftKey && i === f.length - 1) { e.preventDefault(); f[0]?.focus(); }
    }
  }
  const left = (i: TrashItem) => Math.max(0, Math.ceil((i.deleted + (list?.days ?? 30) * 864e5 - Date.now()) / 864e5));
</script>

{#if trash.open}
  <div class="scrim" onclick={close} role="presentation" in:fade out:fade={{ out: true }}></div>
  <div class="dlg card" bind:this={box} role="dialog" aria-modal="true" aria-labelledby="tr-h" tabindex="-1" onkeydown={key} in:pop={{ y: 8 }} out:pop={{ out: true, y: 8 }}>
    <header>
      <h2 id="tr-h"><Trash2 size={18} strokeWidth={1.75} />Trash</h2>
      {#if items.length}<span class="sum">{count(items)} · {sizeText(bytes(items))}</span>{/if}
      <span class="grow"></span>
      <button class="btn sm" onclick={close} data-tip="Close" data-kbd="Esc" aria-label="Close"><X size={18} /></button>
    </header>
    <div class="list">
      {#if !list && !error}
        <div class="msg">Loading…</div>
      {:else if !items.length && !error}
        <div class="msg"><Trash2 size={28} strokeWidth={1.5} /><b>The trash is empty</b><span>What you delete waits here for {list?.days ?? 30} days, so you can take it back.</span></div>
      {/if}
      {#each items.slice(0, shown) as it, i (it.id)}
        <div class="it" class:on={picked.has(it.id)}>
          <button class="pick" role="checkbox" aria-checked={picked.has(it.id)} aria-label="{it.name}, from /{it.from}" onclick={(e) => tick(i, e)}>
            <span class="tick">{#if picked.has(it.id)}<Check size={12} strokeWidth={3} />{/if}</span>
            <FileIcon kind={fileType(it)} />
            <span class="what">
              <span class="name">{it.name}{#if it.replaced}<span class="tag" data-tip="Something with this name is in the folder now. This one comes back beside it, with its own name.">Older version</span>{/if}</span>
              <span class="sub">/{it.from} · {sizeText(it.size)} · <span title={exact(it.deleted)}>{ago(it.deleted)}</span>{#if left(it) <= 7} · <span class="soon">{left(it) <= 1 ? 'goes today' : `${left(it)} days left`}</span>{/if}</span>
            </span>
          </button>
          <button class="btn sm back" disabled={busy} onclick={() => run('restore', [it])} aria-label="Restore {it.name}" data-tip="Put it back in /{it.from}"><Undo2 size={16} strokeWidth={1.75} /><span>Restore</span></button>
        </div>
      {/each}
      {#if items.length > shown}<button class="btn more" onclick={() => (shown += 500)}>Show {Math.min(500, items.length - shown)} more</button>{/if}
    </div>
    {#if error}<div class="err" role="alert"><CircleAlert size={16} /><span class="grow">{error}</span><button class="btn sm" onclick={load}><RefreshCw size={14} />Try again</button></div>{/if}
    {#if items.length}
      <footer>
        {#if asking}
          <span class="ask" role="alert">Remove {asking.length === 1 ? asking[0].name : count(asking)} ({sizeText(bytes(asking))}) for good? This can’t be undone.</span>
          <span class="grow"></span>
          <button class="btn" data-cancel onclick={() => { asking = null; box?.focus(); }} disabled={busy}>Cancel</button>
          <button class="btn kill" onclick={() => asking && run('purge', asking)} disabled={busy}>{busy ? 'Removing…' : 'Remove for good'}</button>
        {:else if chosen.length}
          <span class="note"><b>{chosen.length}</b> picked · {sizeText(bytes(chosen))}</span>
          <span class="grow"></span>
          <button class="btn danger" onclick={() => ask(chosen)} disabled={busy}><Trash2 size={16} strokeWidth={1.75} />Remove for good…</button>
          <button class="btn primary" onclick={() => run('restore', chosen)} disabled={busy}><Undo2 size={16} strokeWidth={1.75} />Restore {chosen.length}</button>
        {:else}
          <span class="note">Items are removed for good after {list?.days} days.</span>
          <span class="grow"></span>
          <button class="btn danger" onclick={() => ask(items)} disabled={busy}><Trash2 size={16} strokeWidth={1.75} />Empty trash…</button>
        {/if}
      </footer>
    {/if}
  </div>
{/if}

<style>
  .dlg { position: fixed; left: 50%; top: 50%; translate: -50% -50%; width: min(680px, calc(100vw - 32px)); height: min(640px, calc(100dvh - 48px)); z-index: 85; outline: none; display: flex; flex-direction: column; overflow: hidden; }
  header, footer { display: flex; align-items: center; gap: 8px; padding: 12px 16px; flex: none; }
  header { border-bottom: 1px solid var(--line2); }
  footer { border-top: 1px solid var(--line2); min-height: 57px; flex-wrap: wrap; }
  .grow { flex: 1; }
  h2 { margin: 0; font-size: 15px; font-weight: 600; display: flex; gap: 8px; align-items: center; }
  h2 :global(svg) { color: var(--accent); }
  .sum, .note { color: var(--text3); font-size: 13px; }
  .note b { color: var(--text); }
  .list { flex: 1; min-height: 0; overflow: auto; padding: 6px; }
  .it { display: flex; align-items: center; gap: 4px; padding-right: 8px; border-radius: var(--r2); content-visibility: auto; contain-intrinsic-height: auto 52px; }
  .it:hover { background: var(--hover); }
  .it.on { background: var(--sel); }
  .pick { flex: 1; min-width: 0; height: 52px; padding: 0 10px; display: flex; align-items: center; gap: 12px; text-align: left; border-radius: var(--r2); }
  .pick:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  .tick { width: 18px; height: 18px; flex: none; display: grid; place-items: center; border: 1.5px solid var(--text3); border-radius: 5px; }
  [aria-checked='true'] .tick { background: var(--accent); border-color: var(--accent); color: var(--on-accent); }
  .what { min-width: 0; display: grid; gap: 2px; }
  .name, .sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .name { font-size: 14px; color: var(--text); }
  .sub { font-size: 12.5px; color: var(--text3); }
  .soon { color: var(--warn); }
  .tag { margin-left: 8px; padding: 1px 6px; font-size: 12.5px; color: var(--text2); border: 1px solid var(--line2); border-radius: 999px; }
  .msg { height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; color: var(--text3); text-align: center; padding: 24px; line-height: 1.5; }
  .msg b { color: var(--text); font-weight: 600; font-size: 15px; }
  .more { margin: 8px auto; display: flex; }
  .err { display: flex; align-items: center; gap: 8px; padding: 8px 16px; font-size: 13px; color: var(--danger); border-top: 1px solid var(--line2); }
  .ask { font-size: 13.5px; color: var(--text); line-height: 1.4; flex: 1 1 260px; }
  .kill { background: var(--danger); color: var(--bg); font-weight: 600; }
  .kill:hover:not(:disabled) { background: var(--danger); filter: brightness(1.12); }
  @media (max-width: 560px) {
    .dlg { width: 100vw; height: 100dvh; border-radius: 0; border: 0; }
    .back span, footer .note { display: none; }
    .back, footer .btn, header .btn { height: 44px; min-width: 44px; }
    .pick { height: 60px; }
  }
</style>
