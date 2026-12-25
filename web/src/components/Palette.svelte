<script lang="ts">
  // Ctrl K / "/": filter this folder, search every volume (server index), or run an action.
  // On a share page (no server search) it falls back to folders seen so far.
  import { Search, Folder, LayoutGrid, Settings, Palette, CornerLeftUp, RefreshCw, Link, Monitor, LogIn, LogOut, PanelLeft, LayoutDashboard, Link2, HardDrive, ListFilter, Trash2, ChartNoAxesColumnDecreasing, Clock, X, Files, ImageUp } from '@lucide/svelte';
  import { openShares } from '../lib/share.svelte';
  import { untrack, type Component } from 'svelte';
  import { app, go, up, refresh, seenDirs } from '../lib/state.svelte';
  import { palette, driveHelp, settings, trash } from '../lib/layers.svelte';
  import { themes, BUILTIN, userId } from '../lib/themes.svelte';
  import { fileType, typeExt, sizeText, ago, TYPES, type FileType } from '../lib/format';
  import { join, baseName, parent, search, shareId, type SearchResults } from '../lib/api';
  import { toggleView, openPreview, copyLinks, openSignIn, signOut, toggleRail, toggleLayout, filterMenu } from '../lib/actions';
  import { canTrash } from '../lib/trash.svelte';
  import { backup, canBackup, handheld } from '../lib/backup.svelte';
  import { canFindDupes, findDupes } from '../lib/dupes.svelte';
  import { pop, fade } from '../lib/motion';
  import FileIcon from './FileIcon.svelte';

  let { onClose }: { onClose: () => void } = $props();
  const setTheme = (pref: string) => { app.theme = pref; app.savePrefs(); };
  const THEME_ACTIONS = $derived([
    { id: 'system', name: 'System' },
    ...BUILTIN.map((b) => ({ id: b.id as string, name: b.name })),
    ...themes.user.map((t) => ({ id: userId(t.id), name: t.name })),
  ]);
  let q = $state('');
  let on = $state(0);
  let input = $state<HTMLInputElement>();
  let list = $state<HTMLDivElement>();
  let found = $state<SearchResults | null>(null);
  let searching = $state(false);
  const everywhere = $derived(!shareId && !!app.info?.features.includes('search'));

  // ----- filters: native selects, so a phone shows its own big list -----
  const MB = 1e6, DAY = 864e5;
  const SIZES = [['', 'Any size'], [`0-${MB}`, 'Under 1 MB'], [`${MB}-${100 * MB}`, '1 to 100 MB'], [`${100 * MB}-`, 'Over 100 MB'], [`${1000 * MB}-`, 'Over 1 GB']];
  const DATES = [['0', 'Any time'], ['1', 'Last 24 hours'], ['7', 'Last 7 days'], ['30', 'Last 30 days'], ['365', 'Last year']];
  const SORTS = [['', 'Best match first'], ['size', 'Biggest first'], ['new', 'Newest first']];
  const NONE = { type: '' as '' | FileType, size: '', days: '0', sort: '' };
  let f = $state({ ...NONE });
  const filtered = $derived(everywhere && (!!f.type || !!f.size || f.days !== '0' || !!f.sort));
  const filter = $derived.by(() => {
    const [min, max] = f.size.split('-').map(Number);
    return { ext: f.type ? typeExt(f.type) : undefined, min, max, after: f.days === '0' ? undefined : Math.round(Date.now() - +f.days * DAY), sort: f.sort };
  });
  function preset(p: Partial<typeof NONE>) {
    f = { ...NONE, ...p };
    q = '';
    input?.focus();
  }

  // Ask the server ~150 ms after typing stops; drop answers to older queries.
  $effect(() => {
    const query = q.trim();
    const by = filter;
    if (!palette.open || !everywhere || (query.length < 2 && !filtered)) {
      found = null;
      searching = false;
      return;
    }
    searching = true;
    const c = new AbortController();
    const t = setTimeout(async () => {
      try {
        found = await search(query, c.signal, filtered ? by : {});
      } catch {
        found = null;
      } finally {
        if (!c.signal.aborted) searching = false;
      }
    }, 150);
    return () => { clearTimeout(t); c.abort(); };
  });

  interface Row { group: string; html: string; sub?: string; icon?: Component<any>; fileKind?: ReturnType<typeof fileType>; kbd?: string; score: number; run: () => void; meta?: string; stay?: boolean }

  const esc = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
  // Substring match wins; otherwise in-order letters, with a bonus for runs.
  function match(query: string, s: string): { score: number; html: string } | null {
    if (!query) return { score: 1, html: esc(s) };
    const L = s.toLowerCase(), Q = query.toLowerCase();
    const at = L.indexOf(Q);
    if (at >= 0) return { score: 1000 - at + (at === 0 ? 500 : 0) - s.length, html: esc(s.slice(0, at)) + '<mark>' + esc(s.slice(at, at + Q.length)) + '</mark>' + esc(s.slice(at + Q.length)) };
    let i = 0, score = 0, last = -2, html = '';
    for (let k = 0; k < s.length; k++) {
      if (i < Q.length && L[k] === Q[i]) { html += '<mark>' + esc(s[k]) + '</mark>'; score += last === k - 1 ? 3 : 1; last = k; i++; }
      else html += esc(s[k]);
    }
    return i === Q.length ? { score, html } : null;
  }

  const ACTIONS: { label: string; icon: Component<any>; kbd?: string; run: () => void; when?: () => boolean; stay?: boolean }[] = [
    { label: 'Biggest files', icon: ChartNoAxesColumnDecreasing, run: () => preset({ sort: 'size' }), when: () => everywhere, stay: true },
    { label: 'Newest files', icon: Clock, run: () => preset({ sort: 'new', type: '' }), when: () => everywhere, stay: true },
    { label: 'Back up photos', icon: ImageUp, run: () => (backup.open = true), when: () => handheld && canBackup() },
    { label: 'Find duplicates', icon: Files, run: () => findDupes(), when: canFindDupes },
    { label: 'Trash', icon: Trash2, run: () => (trash.open = true), when: canTrash },
    { label: 'Toggle grid / list', icon: LayoutGrid, kbd: 'G', run: toggleView },
    { label: 'Show only one type of file', icon: ListFilter, kbd: 'T', run: () => filterMenu(), when: () => app.types.length > 1 },
    { label: 'Collapse or expand the sidebar', icon: PanelLeft, kbd: '[', run: toggleRail },
    { label: 'Layout: islands', icon: LayoutDashboard, run: toggleLayout, when: () => app.layout === 'flat' },
    { label: 'Layout: flat', icon: LayoutDashboard, run: toggleLayout, when: () => app.layout === 'islands' },
    { label: 'Settings', icon: Settings, kbd: ',', run: () => (settings.open = true) },
    { label: 'Go to parent folder', icon: CornerLeftUp, kbd: 'Backspace', run: up, when: () => !!app.path },
    { label: 'Refresh this folder', icon: RefreshCw, kbd: 'R', run: () => refresh() },
    { label: 'Copy link to this folder', icon: Link, run: () => { app.sel.clear(); copyLinks(); } },
    { label: 'Sign in', icon: LogIn, run: () => openSignIn(), when: () => !!app.info?.accounts && !app.user },
    { label: 'Sign out', icon: LogOut, run: signOut, when: () => !!app.user },
    { label: 'Your shared links', icon: Link2, run: () => openShares(), when: () => !!app.user },
    { label: 'All shared links on your volumes', icon: Link2, run: () => openShares(true), when: () => !!app.info?.volumes.some((v) => v.perms.admin) },
    { label: 'Connect as a drive (WebDAV)', icon: HardDrive, run: () => (driveHelp.open = true), when: () => !shareId && !!app.info?.features.includes('dav') },
  ];

  const rows = $derived.by(() => {
    const query = q.trim();
    const out: Row[] = [];
    // With a filter on, this is a file search and nothing else: every hit, with its size and date.
    if (filtered)
      return (found?.hits ?? []).map((h): Row => ({
        group: 'Everywhere', html: (match(query, h.name) ?? { html: esc(h.name) }).html, sub: '/' + parent(h.path), fileKind: fileType(h), score: 0,
        meta: [h.kind === 'file' ? sizeText(h.size) : '', ago(h.modified)].filter(Boolean).join(' · '),
        run: () => (h.kind === 'dir' ? go(h.path) : go(parent(h.path), { focus: h.name })),
      }));
    app.all.forEach((it) => {
      const m = match(query, it.name);
      if (m) out.push({ group: 'In this folder', html: m.html, fileKind: fileType(it), score: m.score, run: () => (it.kind === 'dir' ? go(join(app.path, it.name)) : openPreview(app.reveal(it.name))) });
    });
    for (const h of found?.hits ?? []) {
      if (parent(h.path) === app.path) continue; // already under "In this folder"
      const m = match(query, h.name) ?? { score: 0, html: esc(h.name) };
      out.push({
        group: 'Everywhere', html: m.html, sub: '/' + parent(h.path), fileKind: fileType(h), score: m.score,
        run: () => (h.kind === 'dir' ? go(h.path) : go(parent(h.path), { focus: h.name })),
      });
    }
    for (const d of everywhere ? [] : seenDirs) {
      if (!d || parent(d) === app.path || d === app.path) continue;
      const m = match(query, baseName(d));
      if (m) out.push({ group: 'Folders', html: m.html, sub: '/' + parent(d), icon: Folder, score: m.score, run: () => go(d) });
    }
    if (!query) out.splice(0, out.length, ...out.filter((r) => r.group === 'In this folder').slice(0, 6));
    const themeActs = THEME_ACTIONS.filter((t) => t.id !== app.theme).map((t) => ({ label: `Theme: ${t.name}`, icon: t.id === 'system' ? Monitor : Palette, run: () => setTheme(t.id), kbd: undefined as string | undefined }));
    const acts: Row[] = [...ACTIONS.filter((a) => !a.when || a.when()), ...themeActs].flatMap((a): Row[] => { const m = match(query, a.label); return m ? [{ group: 'Actions', html: m.html, icon: a.icon, kbd: a.kbd, score: m.score, run: a.run, stay: 'stay' in a && a.stay }] : []; });
    const by = (g: string, n: number) => out.filter((r) => r.group === g).sort((a, b) => b.score - a.score).slice(0, n);
    // Server hits keep the server's order (it ranks across all volumes).
    const ev = out.filter((r) => r.group === 'Everywhere').slice(0, 12);
    return query ? [...by('In this folder', 8), ...ev, ...by('Folders', 6), ...acts.slice(0, 4)] : [...acts, ...by('In this folder', 6)];
  });
  const groups = $derived([...new Set(rows.map((r) => r.group))]);

  $effect(() => {
    if (!palette.open) return;
    untrack(() => {
      q = '';
      f = { ...NONE, sort: palette.start };
      palette.start = '';
      on = 0;
      queueMicrotask(() => input?.focus());
    });
  });
  // New query → back to the top; late server results don't move the highlight.
  $effect(() => {
    void q;
    void filter;
    on = 0;
  });
  $effect(() => {
    const i = on;
    list?.querySelector(`[data-p="${i}"]`)?.scrollIntoView({ block: 'nearest' });
  });

  // Focus leaves the input at once: during the 90 ms exit animation a fast next key must reach the app, not the dying input.
  function close() { palette.open = false; onClose(); }
  function pick(i: number) { const r = rows[i]; if (!r) return; if (!r.stay) close(); r.run(); }
  /** Tab goes round inside the dialog: name, filters, name. */
  function filterKey(e: KeyboardEvent) {
    e.stopPropagation();
    const last = e.target === (e.currentTarget as HTMLElement).lastElementChild;
    if (e.key === 'Escape' || (e.key === 'Tab' && !e.shiftKey && last)) { e.preventDefault(); input?.focus(); }
  }
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape') { e.preventDefault(); close(); }
    else if (e.key === 'ArrowDown') { e.preventDefault(); on = Math.min(rows.length - 1, on + 1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); on = Math.max(0, on - 1); }
    else if (e.key === 'Enter') { e.preventDefault(); pick(on); }
    else if (e.key === 'Tab' && everywhere) { if (e.shiftKey) { e.preventDefault(); [...document.querySelectorAll<HTMLElement>('.filters > *')].at(-1)?.focus(); } }
    else if (e.key === 'Tab') e.preventDefault();
  }
</script>

{#if palette.open}
  <div class="scrim" onclick={close} role="presentation" in:fade out:fade={{ out: true }}></div>
  <div class="palette card" role="dialog" aria-modal="true" aria-label="Search and actions" in:pop={{ y: -6 }} out:pop={{ out: true, y: -6 }}>
    <div class="q">
      <Search size={20} strokeWidth={1.75} />
      <input bind:this={input} bind:value={q} onkeydown={key} placeholder={filtered ? 'Any name' : everywhere ? 'Search all files, or run an action' : 'Search this folder, jump to a folder, or run an action'}
        autocomplete="off" spellcheck="false" role="combobox" aria-expanded="true" aria-label="Search" aria-controls="pal-list" aria-activedescendant="pal-{on}" />
      <kbd class="esc">Esc</kbd>
      <button class="btn close" onclick={close} aria-label="Close"><X size={18} /></button>
    </div>
    {#if everywhere}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <div class="filters" role="group" aria-label="Filters" onkeydown={filterKey}>
        <select bind:value={f.type} class:set={f.type} aria-label="Type of file">
          <option value="">Any type</option>
          {#each TYPES as [t, , many] (t)}<option value={t}>{many}</option>{/each}
        </select>
        <select bind:value={f.size} class:set={f.size} aria-label="Size">{#each SIZES as [v, l] (v)}<option value={v}>{l}</option>{/each}</select>
        <select bind:value={f.days} class:set={f.days !== '0'} aria-label="Changed">{#each DATES as [v, l] (v)}<option value={v}>{l}</option>{/each}</select>
        <select bind:value={f.sort} class:set={f.sort} aria-label="Order">{#each SORTS as [v, l] (v)}<option value={v}>{l}</option>{/each}</select>
        {#if filtered}<button class="btn sm" onclick={() => { f = { ...NONE }; input?.focus(); }} aria-label="Clear filters" data-tip="Clear filters"><X size={16} /></button>{/if}
      </div>
    {/if}
    <div class="res" id="pal-list" role="listbox" bind:this={list}>
      {#each groups as g (g)}
        <div class="grp">{g}</div>
        {#each rows as r, i (i)}
          {#if r.group === g}
            <button class="mi" class:on={on === i} id="pal-{i}" data-p={i} role="option" aria-selected={on === i} tabindex="-1"
              onpointermove={() => (on = i)} onclick={() => pick(i)}>
              {#if r.fileKind}<FileIcon kind={r.fileKind} />{:else if r.icon}<r.icon size={16} strokeWidth={1.75} />{/if}
              <span class="grow trunc"><!-- eslint-disable-next-line svelte/no-at-html-tags -->{@html r.html}{#if r.sub}<span class="sub"> {r.sub}</span>{/if}</span>
              {#if r.meta}<span class="meta">{r.meta}</span>{/if}
              {#if r.kbd}<kbd>{r.kbd}</kbd>{/if}
            </button>
          {/if}
        {/each}
      {/each}
      {#if !rows.length}
        {#if searching}
          <div class="none">Searching…</div>
        {:else}
          <div class="none">{#if filtered}No file matches{q.trim() ? ` “${q.trim()}” with` : ''} these filters.{:else}Nothing matches “{q}”.{/if}{#if !everywhere}<br />On a shared link, search covers this folder and folders you have opened.{/if}</div>
        {/if}
      {/if}
      {#if found?.indexing}<div class="foot">Still indexing files: some may be missing for a minute.</div>
      {:else if found?.more}<div class="foot">{filtered ? `The first ${found.hits.length}. Type a name or pick a filter to narrow it down.` : 'Showing the best matches. Type more to narrow it down.'}</div>{/if}
    </div>
  </div>
{/if}

<style>
  .palette { position: fixed; left: 50%; top: 14vh; translate: -50% 0; width: min(620px, calc(100vw - 48px)); z-index: 80; overflow: hidden; }
  .q { display: flex; align-items: center; gap: 10px; padding: 0 14px; border-bottom: 1px solid var(--line2); color: var(--text3); }
  .q input { flex: 1; height: 48px; border: 0; background: none; font-size: 15px; color: var(--text); min-width: 0; }
  .q input::placeholder { color: var(--text3); }
  /* The caret is the focus cue here; a ring inside the card looks like a second box. */
  :global(.kb) .q input:focus-visible { outline: none; }
  .filters { display: flex; align-items: center; gap: 6px; padding: 8px 12px; border-bottom: 1px solid var(--line2); overflow-x: auto; scrollbar-width: none; }
  .filters select { flex: none; height: 28px; padding: 0 6px; border: 1px solid var(--line2); border-radius: 999px; background: var(--surface); color: var(--text2); font: inherit; font-size: 13px; cursor: pointer; }
  .filters select:hover { background: var(--hover); color: var(--text); }
  .filters select.set { border-color: var(--accent); color: var(--text); background: var(--accent-soft); }
  .filters select:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
  .filters option { background: var(--raise); color: var(--text); }
  .meta { color: var(--text3); font-size: 12.5px; white-space: nowrap; font-variant-numeric: tabular-nums; }
  @media (max-width: 560px) { .palette { top: 8px; width: calc(100vw - 16px); } .res { max-height: calc(100dvh - 140px); } .filters select { height: 36px; } .res .mi { min-height: 44px; } }
  .res { max-height: min(52vh, 440px); overflow: auto; padding: 4px; }
  .grp { font-size: 12.5px; color: var(--text3); padding: 10px 10px 4px; }
  .res .mi { min-height: 36px; }
  .trunc { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sub { margin-left: 8px; color: var(--text3); font-size: 12.5px; }
  .close { display: none; }
  @media (pointer: coarse) { .esc { display: none; } .close { display: flex; height: 44px; min-width: 44px; margin-right: -10px; } }
  .res :global(mark) { background: none; color: var(--accent); font-weight: 600; }
  .none { padding: 24px; text-align: center; color: var(--text3); line-height: 1.6; }
  .foot { padding: 8px 12px; font-size: 12.5px; color: var(--text3); border-top: 1px solid var(--line2); }
</style>
