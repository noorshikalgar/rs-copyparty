<script lang="ts">
  // Duplicates: files with exactly the same content, the ones that take the most space first. The person ticks what
  // goes to the trash; one copy of each always stays.
  import { Files, X, CircleAlert, Check, RefreshCw, Trash2, Lock, FolderOpen } from '@lucide/svelte';
  import { untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { toast, trash } from '../lib/layers.svelte';
  import { dupes, look, extras, toTrash, type Found, type Group } from '../lib/dupes.svelte';
  import { hasThumb, thumbUrl, baseName, parent } from '../lib/api';
  import { app, go, refresh, loadInfo } from '../lib/state.svelte';
  import { fileType, kind, sizeText, ago, exact } from '../lib/format';
  import { pop, fade } from '../lib/motion';
  import FileIcon from './FileIcon.svelte';

  let { onClose }: { onClose: () => void } = $props();
  let found = $state.raw<Found | null>(null);
  let part = $state<number | null>(0);
  let error = $state('');
  let busy = $state(false);
  let shown = $state(60);
  let box = $state<HTMLDivElement>();
  let ctl: AbortController | null = null;
  const picked = new SvelteSet<string>();
  const groups = $derived(found?.groups ?? []);
  const bytes = $derived(groups.reduce((n, g) => n + g.size * g.files.filter((f) => picked.has(f.path)).length, 0));
  const where = $derived(dupes.dir ? baseName(dupes.dir) : 'all folders');

  $effect(() => {
    if (!dupes.open) return;
    void dupes.dir;
    untrack(() => void start());
    queueMicrotask(() => box?.focus());
    return () => ctl?.abort();
  });
  async function start() {
    ctl?.abort();
    const c = (ctl = new AbortController());
    found = null;
    error = '';
    part = 0;
    shown = 60;
    picked.clear();
    try {
      const f = await look(dupes.dir, (p) => ctl === c && (part = p), c.signal);
      if (ctl === c) found = f;
    } catch (e) {
      if (ctl === c && (e as Error).name !== 'AbortError') error = (e as Error).message;
    }
  }
  function close() {
    ctl?.abort();
    dupes.open = false;
    onClose();
  }
  /** The last copy of a file can't be ticked. */
  const last = (g: Group, path: string) => !picked.has(path) && g.files.every((f) => f.path === path || picked.has(f.path));
  function tick(g: Group, path: string) {
    if (!picked.delete(path) && !last(g, path)) picked.add(path);
  }
  const spare = $derived(groups.flatMap(extras));
  function pickSpare() {
    picked.clear();
    for (const p of spare) picked.add(p);
  }
  async function remove() {
    if (busy || !picked.size) return;
    busy = true;
    error = '';
    const paths = [...picked];
    const size = bytes;
    try {
      await toTrash(paths);
      const gone = new Set(paths);
      const left = groups.map((g) => ({ ...g, files: g.files.filter((f) => !gone.has(f.path)) })).filter((g) => g.files.length > 1);
      const f = found!;
      found = { ...f, groups: left, count: f.count - (groups.length - left.length), extra: f.extra - size };
      picked.clear();
      void refresh(undefined, false);
      void loadInfo();
      toast(`Moved ${paths.length === 1 ? baseName(paths[0]) : `${paths.length} files`} to trash. Empty it to free ${sizeText(size)}.`, {
        icon: Trash2, kind: 'ok', ms: 10000, action: { label: 'Open trash', run: () => { close(); trash.open = true; } },
      });
    } catch (e) {
      // Some may be gone by now: look again rather than show what may no longer be true.
      const why = (e as Error).message;
      await start();
      error = why;
    }
    busy = false;
    box?.focus();
  }
  function show(path: string) {
    close();
    void go(parent(path), { focus: baseName(path) });
  }
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape') { e.preventDefault(); if (picked.size) picked.clear(); else return close(); box?.focus(); }
    else if (e.key === 'Tab' && box) {
      const f = [...box.querySelectorAll<HTMLElement>('button:not(:disabled)')];
      const i = f.indexOf(document.activeElement as HTMLElement);
      if (e.shiftKey && i <= 0) { e.preventDefault(); f.at(-1)?.focus(); }
      else if (!e.shiftKey && i === f.length - 1) { e.preventDefault(); f[0]?.focus(); }
    }
  }
</script>

{#if dupes.open}
  <div class="scrim" onclick={close} role="presentation" in:fade out:fade={{ out: true }}></div>
  <div class="dlg card" bind:this={box} role="dialog" aria-modal="true" aria-labelledby="du-h" tabindex="-1" onkeydown={key} in:pop={{ y: 8 }} out:pop={{ out: true, y: 8 }}>
    <header>
      <h2 id="du-h"><Files size={18} strokeWidth={1.75} /><span class="trunc">Duplicates in {where}</span></h2>
      {#if found?.count}<span class="sum">{sizeText(found.extra)} in extra copies</span>{/if}
      <span class="grow"></span>
      {#if dupes.dir}<button class="btn sm" onclick={() => (dupes.dir = '')} disabled={busy}>Look everywhere</button>{/if}
      <button class="btn sm" onclick={close} data-tip="Close" data-kbd="Esc" aria-label="Close"><X size={18} /></button>
    </header>
    <div class="list">
      {#if !found && !error}
        <div class="msg" role="status">
          <b>{part === null ? 'Waiting for another search to finish…' : `Comparing files… ${Math.min(99, Math.floor(part * 100))}%`}</b>
          <div class="bar" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.floor((part ?? 0) * 100)}><i style:width="{(part ?? 0) * 100}%"></i></div>
          <span>Files of the same size are read to the end, so big ones take a while. Closing this stops it.</span>
        </div>
      {:else if found && !groups.length}
        <div class="msg"><Check size={28} strokeWidth={1.5} /><b>No duplicates</b><span>{found.looked.toLocaleString()} {found.looked === 1 ? 'file' : 'files'} checked in {where}.</span></div>
      {/if}
      {#each groups.slice(0, shown) as g (g.files[0].path)}
        {@const name = baseName(g.files[0].path)}
        {@const k = kind({ name, kind: 'file' })}
        <section aria-label={name}>
          <div class="gh">
            <span class="pic">
              {#if hasThumb(k, name, app.info)}<img src={thumbUrl(g.files[0].path, 320, g.files[0].modified)} alt="" loading="lazy" onerror={(e) => (e.currentTarget as HTMLElement).remove()} />{/if}
              <FileIcon kind={fileType({ name, kind: 'file' })} size={18} />
            </span>
            <span class="what"><span class="name">{name}</span><span class="sub">{g.files.length} copies, {sizeText(g.size)} each</span></span>
          </div>
          {#each g.files as f, i (f.path)}
            {@const on = picked.has(f.path)}
            {@const stays = f.can_delete && last(g, f.path)}
            <div class="it" class:on>
              <button class="pick" role="checkbox" aria-checked={on} disabled={!f.can_delete || stays || busy} onclick={() => tick(g, f.path)}
                aria-label="{baseName(f.path)} in /{parent(f.path)}" data-tip={stays ? 'One copy always stays' : f.can_delete ? undefined : 'Your account can’t delete here'}>
                <span class="tick">{#if on}<Check size={12} strokeWidth={3} />{:else if !f.can_delete}<Lock size={11} strokeWidth={2} />{/if}</span>
                <span class="path">{#if baseName(f.path) !== name}<b>{baseName(f.path)}</b><i>&nbsp;in&nbsp;</i>{/if}<span>/{parent(f.path)}</span></span>
                {#if i === 0 && g.files[1].modified !== f.modified}<span class="tag">Oldest</span>{/if}
                {#if f.modified}<span class="date" title={exact(f.modified)}>{ago(f.modified)}</span>{/if}
              </button>
              <button class="btn sm" onclick={() => show(f.path)} aria-label="Show {f.path} in its folder" data-tip="Show in folder"><FolderOpen size={16} strokeWidth={1.75} /></button>
            </div>
          {/each}
        </section>
      {/each}
      {#if groups.length > shown}<button class="btn more" onclick={() => (shown += 200)}>Show {Math.min(200, groups.length - shown)} more</button>{/if}
      {#if found && found.count > groups.length && groups.length <= shown && groups.length}<p class="foot">These are the biggest. Remove some and look again to see the other {(found.count - groups.length).toLocaleString()}.</p>{/if}
    </div>
    {#if error}<div class="err" role="alert"><CircleAlert size={16} /><span class="grow">{error}</span><button class="btn sm" onclick={start}><RefreshCw size={14} />Try again</button></div>{/if}
    {#if groups.length}
      <footer>
        {#if picked.size}
          <span class="note"><b>{picked.size}</b> picked · {sizeText(bytes)}</span>
          <span class="grow"></span>
          <button class="btn" onclick={() => { picked.clear(); box?.focus(); }} disabled={busy}>Clear</button>
          <button class="btn primary" onclick={remove} disabled={busy}><Trash2 size={16} strokeWidth={1.75} />{busy ? 'Moving…' : 'Move to trash'}</button>
        {:else}
          <span class="note">Pick what can go. One copy of each always stays.</span>
          <span class="grow"></span>
          <button class="btn" onclick={pickSpare} disabled={!spare.length} data-tip={spare.length ? undefined : 'Your account can’t delete any of these'}>Pick all but the oldest</button>
        {/if}
      </footer>
    {/if}
  </div>
{/if}

<style>
  .dlg { position: fixed; left: 50%; top: 50%; translate: -50% -50%; width: min(720px, calc(100vw - 32px)); height: min(680px, calc(100dvh - 48px)); z-index: 85; outline: none; display: flex; flex-direction: column; overflow: hidden; }
  header, footer { display: flex; align-items: center; gap: 8px; padding: 12px 16px; flex: none; }
  header { border-bottom: 1px solid var(--line2); }
  footer { border-top: 1px solid var(--line2); min-height: 57px; flex-wrap: wrap; }
  .grow { flex: 1; }
  h2 { margin: 0; font-size: 15px; font-weight: 600; display: flex; gap: 8px; align-items: center; min-width: 0; }
  h2 :global(svg) { color: var(--accent); flex: none; }
  .trunc { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .sum, .note { color: var(--text3); font-size: 13px; }
  .sum { white-space: nowrap; }
  .note b { color: var(--text); }
  .list { flex: 1; min-height: 0; overflow: auto; padding: 6px; }
  section { padding: 8px 0; content-visibility: auto; contain-intrinsic-height: auto 150px; }
  section + section { border-top: 1px solid var(--line); }
  .gh { display: flex; align-items: center; gap: 12px; padding: 4px 10px; }
  .pic { position: relative; flex: none; width: 44px; height: 44px; border-radius: var(--r2); background: var(--surface); border: 1px solid var(--line); display: grid; place-items: center; overflow: hidden; }
  .pic img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .what { min-width: 0; display: grid; gap: 2px; }
  .name, .path { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .name { font-size: 14px; color: var(--text); font-weight: 500; }
  .sub { font-size: 12.5px; color: var(--text3); }
  .it { display: flex; align-items: center; gap: 4px; padding-right: 8px; border-radius: var(--r2); }
  .it:hover { background: var(--hover); }
  .it.on { background: var(--sel); }
  .pick { flex: 1; min-width: 0; height: 36px; padding: 0 10px 0 23px; display: flex; align-items: center; gap: 12px; text-align: left; border-radius: var(--r2); font-size: 13px; color: var(--text2); cursor: pointer; }
  .pick:disabled { cursor: default; }
  .pick:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  .pick b { font-weight: 500; color: var(--text); }
  .pick i { font-style: normal; }
  .tick { width: 18px; height: 18px; flex: none; display: grid; place-items: center; border: 1.5px solid var(--text3); border-radius: 5px; }
  .pick:disabled .tick { border-color: var(--line2); color: var(--text3); }
  [aria-checked='true'] .tick { background: var(--accent); border-color: var(--accent); color: var(--on-accent); }
  .path { flex: 1; min-width: 0; }
  .tag { padding: 1px 6px; font-size: 12.5px; color: var(--text2); border: 1px solid var(--line2); border-radius: 999px; }
  .date { flex: none; font-size: 12.5px; color: var(--text3); }
  .msg { height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; color: var(--text3); text-align: center; padding: 24px; line-height: 1.5; font-size: 13.5px; }
  .msg b { color: var(--text); font-weight: 600; font-size: 15px; font-variant-numeric: tabular-nums; }
  .msg span { max-width: 44ch; }
  .bar { width: min(260px, 70%); height: 4px; border-radius: 2px; background: var(--line2); overflow: hidden; margin: 4px 0; }
  .bar i { display: block; height: 100%; background: var(--accent); transition: width 0.4s linear; }
  .more { margin: 8px auto; display: flex; }
  .foot { margin: 8px 16px; color: var(--text3); font-size: 13px; text-align: center; }
  .err { display: flex; align-items: center; gap: 8px; padding: 8px 16px; font-size: 13px; color: var(--danger); border-top: 1px solid var(--line2); }
  @media (max-width: 560px) {
    .dlg { width: 100vw; height: 100dvh; border-radius: 0; border: 0; }
    .sum { display: none; }
    footer .btn, header .btn, .it .btn { height: 44px; min-width: 44px; }
    .pick { height: 48px; padding-left: 10px; }
    /* Name above, folder below: beside each other the folder would be cut off. */
    .path b, .path b ~ span { display: block; overflow: hidden; text-overflow: ellipsis; }
    .path b ~ span { font-size: 12.5px; color: var(--text3); }
    .path i { display: none; }
  }
</style>
