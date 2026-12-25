<script lang="ts">
  // What is inside a zip, to look at only: nothing is unpacked on the server and nothing can be changed.
  import { ChevronRight, Lock, FolderOpen, Download, FileArchive, PackageOpen } from '@lucide/svelte';
  import { kind, fileType, sizeText, size, ago, exact } from '../lib/format';
  import { download } from '../lib/clipboard';
  import { isPlainZip, tryUnzip } from '../lib/actions';
  import { app } from '../lib/state.svelte';
  import { shareId } from '../lib/api';
  import FileIcon from '../components/FileIcon.svelte';
  import FileView from './FileView.svelte';
  import { useOuter, type ViewFile } from './bar.svelte';
  import { listZip, openEntry, rowsIn, ZipError, type ZipEntry, type Row } from './zip';

  let { file, onClose, onFail }: { file: ViewFile; onClose: () => void; onFail: (e: unknown) => void } = $props();

  function unzip() {
    const { name } = file; // gone once the viewer closes
    onClose();
    void tryUnzip(name);
  }

  const MAX_ROWS = 2000;
  let all = $state.raw<ZipEntry[] | null>(null);
  let dir = $state('');
  let list = $state<HTMLDivElement>();
  /** The file opened from inside. */
  let open = $state.raw<{ row: Row; url: string; err: string } | null>(null);
  let opening = $state('');
  let job: AbortController | null = null;

  $effect(() => {
    const ctl = new AbortController();
    listZip(file.url, file.size, ctl.signal).then((l) => (all = l), (e) => e.name !== 'AbortError' && onFail(e));
    return () => {
      ctl.abort();
      drop();
    };
  });
  const rows = $derived(all ? rowsIn(all, dir) : []);
  const crumbs = $derived(dir ? dir.split('/') : []);
  const files = $derived(all?.filter((e) => !e.dir) ?? []);
  const sum = $derived(files.reduce((a, e) => a + e.size, 0));

  function drop() {
    job?.abort();
    job = null;
    opening = '';
    if (open?.url) URL.revokeObjectURL(open.url);
    open = null;
  }
  const focusRow = (path?: string) =>
    queueMicrotask(() => {
      const b = [...(list?.querySelectorAll<HTMLElement>('.zr') ?? [])];
      (b.find((x) => x.dataset.path === path) ?? b[0] ?? list)?.focus();
    });
  function into(d: string, from?: string) {
    drop();
    dir = d;
    focusRow(from);
  }
  async function show(r: Row) {
    if (!r.entry) return into(r.path);
    drop();
    const mine = (job = new AbortController());
    opening = r.path;
    try {
      const b = await openEntry(file.url, r.entry, mine.signal);
      if (mine.signal.aborted) return;
      // Browsers draw an SVG only when it says what it is. Nothing here is ever opened as a page.
      const type = /\.svg$/i.test(r.name) ? 'image/svg+xml' : '';
      open = { row: r, url: URL.createObjectURL(type ? new Blob([b], { type }) : b), err: '' };
      (document.querySelector('.viewer') as HTMLElement | null)?.focus();
    } catch (e) {
      if (mine.signal.aborted) return;
      open = { row: r, url: '', err: e instanceof ZipError ? e.message : 'The server can’t be reached. Try again in a moment.' };
    } finally {
      if (job === mine) opening = '';
    }
  }
  function back() {
    if (open || opening) {
      const p = open?.row.path ?? opening;
      drop();
      focusRow(p);
    } else if (dir) into(crumbs.slice(0, -1).join('/'), dir);
    else onClose();
  }
  // With a file open, ← → go through the files of this folder in the zip.
  const near = $derived(rows.filter((r) => r.entry));
  const at = $derived(open ? near.findIndex((r) => r.path === open!.row.path) : -1);
  const step = (d: number) => near.length > 1 && void show(near[(at + d + near.length) % near.length]);
  useOuter(() => (open || dir || opening ? { back, nav: open ? { pos: at, total: near.length, step } : null } : null));

  function key(e: KeyboardEvent) {
    const b = [...list!.querySelectorAll<HTMLElement>('.zr')];
    const i = b.indexOf(document.activeElement as HTMLElement);
    const to = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: b.length - 1 }[e.key];
    if (to !== undefined) b[Math.max(0, Math.min(b.length - 1, to))]?.focus();
    else if (e.key === 'Backspace') back();
    else return;
    e.preventDefault();
  }
  $effect(() => {
    if (all) focusRow();
  });
</script>

{#if all}
  <div class="zip">
    <div class="strip">
      <nav class="path" aria-label="Inside the zip">
        <button class="btn" onclick={() => into('')} aria-current={!dir && !open}><FileArchive size={16} /><span class="trunc">Contents</span></button>
        {#each crumbs as c, i (i)}<ChevronRight size={14} /><button class="btn" onclick={() => into(crumbs.slice(0, i + 1).join('/'))}><span class="trunc">{c}</span></button>{/each}
        {#if open}<ChevronRight size={14} /><span class="here trunc">{open.row.name}</span>{/if}
      </nav>
      {#if open?.url}
        <button class="btn" onclick={() => download(open!.url, open!.row.name)}><Download size={16} />Save this file</button>
      {:else if !open}
        <span class="sum">{files.length.toLocaleString()} {files.length === 1 ? 'file' : 'files'}, {sizeText(sum)} unpacked</span>
        {#if file.path && isPlainZip(file.name) && !shareId && !app.readOnly && app.perms.read && app.info?.features.includes('pack')}
          <button class="btn" onclick={unzip}><PackageOpen size={16} />Unzip here</button>
        {/if}
      {/if}
    </div>
    <div class="in">
      {#if open?.url}
        <!-- A list of one, so what is on screen keeps its own values while it is taken away. -->
        {#each [open] as o (o.url)}<FileView inZip onStep={step} onClose={back} file={{ name: o.row.name, size: o.row.size, url: o.url, kind: kind({ name: o.row.name, kind: 'file' }), path: '', modified: o.row.modified }} />{/each}
      {:else if open}
        <div class="msg"><Lock size={40} strokeWidth={1.25} /><h3>{open.row.name} can’t be opened</h3><p>{open.err}</p><button class="btn" onclick={back}>Back to the list</button></div>
      {:else if rows.length}
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions (arrows move between the buttons inside) -->
        <div bind:this={list} class="rows" role="list" onkeydown={key}>
          <div class="cols" aria-hidden="true"><span></span><span>Name</span><span class="r">Size</span><span class="r mod">Modified</span></div>
          {#each rows.slice(0, MAX_ROWS) as r (r.path + (r.entry ? '' : '/'))}
            {@const s = size(r.size)}
            <div role="listitem">
              <button class="zr" data-path={r.path} aria-busy={opening === r.path} onclick={() => show(r)}>
                <FileIcon kind={fileType({ name: r.name, kind: r.entry ? 'file' : 'dir' })} />
                <span class="name trunc">{r.name}{#if r.entry?.locked}<span class="lock" data-tip="Locked with a password"><Lock size={12} aria-label="Locked" /></span>{/if}</span>
                <span class="r">{#if opening === r.path}Opening…{:else}{s.value} <u>{s.unit}</u>{/if}</span>
                <span class="r mod" data-tip={r.modified ? exact(r.modified) : undefined}>{r.modified ? ago(r.modified) : ''}</span>
              </button>
            </div>
          {/each}
          {#if rows.length > MAX_ROWS}<p class="more">Showing the first {MAX_ROWS.toLocaleString()} of {rows.length.toLocaleString()} items.</p>{/if}
        </div>
      {:else}
        <div class="msg"><FolderOpen size={40} strokeWidth={1.25} /><h3>{all.length ? 'This folder is empty' : 'This zip is empty'}</h3></div>
      {/if}
    </div>
  </div>
{:else}
  <div class="msg"><span class="spin" role="status" aria-label="Loading"></span></div>
{/if}

<style>
  .zip { height: 100%; display: grid; grid-template-rows: 44px minmax(0, 1fr); }
  .strip { display: flex; align-items: center; gap: 12px; padding: 0 16px 0 8px; border-bottom: 1px solid var(--line); background: var(--surface); }
  .path { display: flex; align-items: center; gap: 2px; min-width: 0; flex: 1; color: var(--text3); overflow: hidden; }
  .path .btn { min-width: 40px; flex: 0 1 auto; }
  .path .btn[aria-current='true'] { color: var(--text); }
  .trunc { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .here { color: var(--text); padding: 0 8px; min-width: 60px; }
  .sum { color: var(--text3); font-size: 12.5px; white-space: nowrap; }
  .in { position: relative; min-height: 0; }
  .rows { height: 100%; overflow: auto; padding: 8px max(8px, calc(50% - 520px)) 24px; }
  .cols, .zr { display: grid; grid-template-columns: 16px minmax(0, 1fr) 90px 120px; gap: 12px; align-items: center; width: 100%; padding: 0 12px; }
  .cols { height: 32px; color: var(--text2); font-size: 12.5px; }
  .zr { height: 36px; border-radius: var(--r2); text-align: left; }
  .zr:hover { background: var(--hover); }
  .zr:focus { background: var(--hover); }
  .zr:focus-visible { outline-offset: -2px; }
  .r { text-align: right; color: var(--text2); font-size: 12.5px; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .r u { text-decoration: none; color: var(--text3); }
  .lock { margin-left: 8px; color: var(--warn); }
  .more { text-align: center; color: var(--text3); }
  .msg { height: 100%; display: grid; place-content: center; justify-items: center; text-align: center; gap: 4px; color: var(--text2); padding: 24px; }
  .msg > :global(svg) { color: var(--text3); }
  .msg h3 { margin: 8px 0 0; font-size: 15px; color: var(--text); overflow-wrap: anywhere; }
  .msg p { margin: 0 0 12px; max-width: 420px; }
  .spin { width: 24px; height: 24px; border-radius: 50%; border: 2px solid var(--line2); border-top-color: var(--accent); animation: spin 0.8s linear infinite, show 0.1s 0.2s backwards; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @keyframes show { from { opacity: 0; } }
  @media (max-width: 760px) {
    .mod, .sum { display: none; }
    .cols, .zr { grid-template-columns: 16px minmax(0, 1fr) 80px; }
    .zr { height: 44px; }
    .strip { padding-right: 8px; }
  }
</style>
