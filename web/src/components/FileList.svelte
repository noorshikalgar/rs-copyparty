<script lang="ts">
  import { ArrowUp, ArrowDown, Download, Ellipsis, FolderX, FolderOpen, FolderUp, Upload, WifiOff, RefreshCw, CornerLeftUp, Lock, LogIn, ShieldX, Link2, HardDrive, Play, ListFilter, X, Check } from '@lucide/svelte';
  import { app, go, refresh, up } from '../lib/state.svelte';
  import { size, ago, exact, kind, fileType, typeName, typeNames, ext, sizeText } from '../lib/format';
  import { thumbUrl, hasThumb, join, parent, baseName, shareId } from '../lib/api';
  import { drag, dragStart, dragEnd, dragOver, dropOn } from '../lib/drag.svelte';

  import { flushSync, untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { itemMenu, bgMenu, openPreview, downloadTargets, pickFiles, openSignIn, signOut, filterMenu } from '../lib/actions';
  import { preview } from '../lib/layers.svelte';
  import FileIcon from './FileIcon.svelte';

  let el: HTMLDivElement;
  export const focus = () => el?.focus({ preventScroll: true });
  export const rowRect = (i: number) => {
    reveal(i);
    flushSync();
    return el?.querySelector(`[data-i="${i}"]`)?.getBoundingClientRect();
  };

  // ----- very long lists: only the rows near the window are on the page -----
  const LONG = 400;
  const SPARE = 12; // lines above and below, so a fast scroll shows no gap
  const long = $derived(app.items.length > LONG);
  let top = $state(0);
  let height = $state(800);
  /** Height of one line (with its gap), and how many items stand on it. */
  let line = $state(36);
  let across = $state(1);
  const end = $derived(long ? Math.min(app.items.length, (Math.ceil((top + height) / line) + SPARE) * across) : app.items.length);
  const first = $derived(long ? Math.max(0, Math.min(Math.floor(top / line), Math.floor(end / across)) - SPARE) * across : 0);
  const shown = $derived(long ? app.items.slice(first, end) : app.items);
  const before = $derived((first / across) * line);
  const after = $derived(Math.ceil((app.items.length - end) / across) * line);
  const seam = $derived(app.view === 'grid' ? 8 : 0);
  function measure() {
    const one = el?.querySelector<HTMLElement>('[data-i]');
    if (!one) return;
    const grid = app.view === 'grid';
    height = el.clientHeight;
    line = one.offsetHeight + (grid ? 8 : 0) || line;
    across = grid ? getComputedStyle(el).gridTemplateColumns.split(' ').length : 1;
  }
  $effect(() => {
    void app.view;
    void long;
    if (!el) return;
    measure();
    const o = new ResizeObserver(measure);
    o.observe(el);
    return () => o.disconnect();
  });
  /** Scroll so that item `i` can be seen, also when it is not on the page yet. */
  function reveal(i: number, block: 'nearest' | 'center' = 'nearest') {
    const at = el?.querySelector(`[data-i="${i}"]`);
    if (at) return at.scrollIntoView({ block });
    if (!el || !long) return;
    const y = (app.view === 'grid' ? 16 : 0) + Math.floor(i / across) * line;
    el.scrollTop = block === 'center' ? y - (height - line) / 2 : y < el.scrollTop ? y : y + line - height;
    top = el.scrollTop;
  }
  // Another folder starts at its top, or at the item it was opened for (the folder you came from, a search hit).
  $effect(() => {
    void app.shownPath;
    untrack(() => {
      if (!el) return;
      el.scrollTop = top = 0;
      if (app.cur > 0) queueMicrotask(() => reveal(app.cur, 'center'));
    });
  });

  const SORTS = [
    { key: 'name', label: 'Name' },
    { key: 'type', label: 'Type' },
    { key: 'size', label: 'Size' },
    { key: 'modified', label: 'Modified' },
  ] as const;
  function sortBy(key: (typeof SORTS)[number]['key']) {
    const keep = app.items[app.cur]?.name;
    app.sort = app.sort.key === key ? { key, dir: app.sort.dir === 1 ? -1 : 1 } : { key, dir: key === 'name' || key === 'type' ? 1 : -1 };
    app.savePrefs();
    const i = keep ? app.items.findIndex((x) => x.name === keep) : -1;
    if (i >= 0) app.cur = app.anchor = i;
  }

  // Keep the cursor row in view when it moves by keyboard, and under an open file (so closing it shows where you are).
  $effect(() => {
    const i = app.cur;
    if (!app.kb && preview.name === null) return;
    queueMicrotask(() => reveal(i));
  });

  // ----- filter by type -----
  const filtered = $derived(app.filter.size > 0);
  /** Chips earn their line once the list is long and mixed. A filter that is on always shows. */
  const chips = $derived(filtered || (app.types.length > 1 && app.fileCount >= 10));
  const shownFiles = $derived(app.items.filter((x) => x.kind === 'file').length);
  /** A chip shows only that type; tapping it again brings everything back. */
  function pick(e: MouseEvent, t: (typeof app.types)[number][0] | null) {
    const only = t && !(app.filter.size === 1 && app.filter.has(t));
    app.setFilter(only ? [t] : []);
    if (e.detail) focus();
    (e.currentTarget as HTMLElement).scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }
  // A new filter is a new list: start at its top.
  $effect(() => {
    void [...app.filter];
    if (el) el.scrollTop = top = 0;
  });

  const idx = (e: Event) => {
    const r = (e.target as Element).closest('[data-i]') as HTMLElement | null;
    return r ? +r.dataset.i! : -1;
  };
  // ----- touch: a tap opens, a long press picks -----
  const coarse = matchMedia('(pointer: coarse)').matches;
  let touch = false;
  let held = false; // the long press did its work: ignore the click that follows
  let hold: ReturnType<typeof setTimeout> | undefined;
  let from = { x: 0, y: 0 };
  function down(e: PointerEvent) {
    touch = e.pointerType === 'touch';
    held = false;
    clearTimeout(hold);
    const i = idx(e);
    if (!touch || i < 0 || app.stale || (e.target as Element).closest('[data-act]')) return;
    from = { x: e.clientX, y: e.clientY };
    hold = setTimeout(() => pickHeld(i), 420);
  }
  function pickHeld(i: number) {
    clearTimeout(hold);
    if (held || app.stale || !app.items[i]) return;
    held = true;
    if (!app.picking) app.sel.clear();
    app.picking = true;
    app.toggle(i);
    navigator.vibrate?.(12);
  }
  function moved(e: PointerEvent) {
    if (drag.paths.length) dragEnd(); // the pointer moves again, so no drag is going on (its row may be gone)
    if (Math.hypot(e.clientX - from.x, e.clientY - from.y) > 10) clearTimeout(hold);
  }
  // Picking ends when nothing is picked any more, however that happened.
  $effect(() => {
    if (app.picking && !app.sel.size) app.picking = false;
  });
  function open(i: number) {
    const it = app.items[i];
    if (it.kind === 'dir') go(join(app.path, it.name));
    else openPreview(i);
  }

  const folderAt = (e: Event) => {
    const it = app.items[idx(e)];
    return it?.kind === 'dir' && !app.stale ? join(app.path, it.name) : null;
  };
  function click(e: MouseEvent) {
    if (app.stale) return;
    if (held) return void (held = false);
    const act = (e.target as Element).closest('[data-act]') as HTMLElement | null;
    const i = idx(e);
    if (i < 0) {
      if (app.picking) return; // a slip beside the files must not undo the picking
      if (!e.ctrlKey && !e.metaKey && !e.shiftKey) app.sel.clear();
      return;
    }
    if (act) {
      if (!app.sel.has(app.items[i].name)) app.selectOnly(i);
      const r = act.getBoundingClientRect();
      if (act.dataset.act === 'dl') return downloadTargets();
      return itemMenu(r.right, r.bottom + 4, { alignRight: true, fromKey: e.detail === 0, flipY: r.top - 4 });
    }
    if (touch && !e.shiftKey && !e.ctrlKey && !e.metaKey) return app.picking ? app.toggle(i) : open(i);
    if (e.shiftKey) app.range(i);
    else if (e.ctrlKey || e.metaKey) app.toggle(i);
    else app.selectOnly(i);
  }
  function dbl(e: MouseEvent) {
    if (app.stale || touch) return; // a tap has opened it already
    const i = idx(e);
    if (i < 0 || (e.target as Element).closest('[data-act]')) return;
    open(i);
  }
  function ctx(e: MouseEvent) {
    e.preventDefault();
    if (app.stale) return;
    const i = idx(e);
    if (touch && i >= 0) return pickHeld(i); // Android sends this for a long press
    if (i >= 0) {
      if (!app.sel.has(app.items[i].name)) app.selectOnly(i);
      else app.cur = i;
      itemMenu(e.clientX, e.clientY);
    } else {
      app.sel.clear();
      bgMenu(e.clientX, e.clientY);
    }
  }
  // Images whose thumbnail failed (unreadable, unsupported): show the icon instead of a broken picture.
  const bad = new SvelteSet<string>();
  const err = $derived(app.error);
  const stale = $derived(!!err && err.offline && app.entries.length > 0);
  const firstLoad = $derived(app.shownPath === null);
</script>

{#snippet sorter(s: (typeof SORTS)[number])}
      <button class="{s.key}" class:num={s.key === 'size' || s.key === 'modified'} class:on={app.sort.key === s.key} onclick={() => sortBy(s.key)}
        data-tip={app.sort.key === s.key ? `Sorted by ${s.label.toLowerCase()}, ${app.sort.dir === 1 ? 'ascending' : 'descending'}. Click to reverse.` : `Sort by ${s.label.toLowerCase()}`}>
        {s.label}
        {#if app.sort.key === s.key}{#if app.sort.dir === 1}<ArrowUp size={13} />{:else}<ArrowDown size={13} />{/if}{/if}
      </button>
{/snippet}

<!-- Where the Type column has no room (phones, narrow windows, the grid), chips do its job: one tap shows one type. -->
{#if chips && app.items.length > 0}
  <div class="chips" class:always={app.view === 'grid'} role="group" aria-label="Show only" data-typefilter>
    <button class="chip" aria-pressed={!filtered} onclick={(e) => pick(e, null)}>All <span>{app.fileCount}</span></button>
    {#each app.types as [t, n] (t)}
      <button class="chip" aria-pressed={app.filter.has(t)} onclick={(e) => pick(e, t)}>{typeNames(t)} <span>{n}</span></button>
    {/each}
  </div>
{/if}

{#if app.view === 'list' && app.items.length > 0}
  <div class="cols" role="presentation">
    <span></span>
    {#each SORTS as s (s.key)}
      {#if s.key === 'type'}
        <span class="typehead">
          {@render sorter(s)}
          {#if app.types.length > 1}
            <button class="funnel" class:lit={filtered} data-typefilter aria-haspopup="menu" aria-label={filtered ? 'Change which types are shown' : 'Show only some types'}
              data-tip={filtered ? 'Change which types are shown' : 'Show only some types'} data-kbd="T" onclick={(e) => filterMenu(e.currentTarget, e.detail === 0)}><ListFilter size={14} strokeWidth={2} /></button>
          {/if}
        </span>
      {:else}{@render sorter(s)}{/if}
    {/each}
    <span></span>
  </div>
  {#if filtered}
    <div class="only">
      <span class="say" role="status">Showing <b>{shownFiles}</b> of {app.fileCount} files</span>
      {#each app.types.filter(([t]) => app.filter.has(t)) as [t] (t)}
        <button class="tag" onclick={() => { app.toggleType(t); focus(); }} data-tip="Take {typeNames(t).toLowerCase()} out of the filter" aria-label="Take {typeNames(t)} out of the filter">{typeNames(t)}<X size={14} /></button>
      {/each}
      <button class="tag clear" onclick={() => { app.setFilter([]); focus(); }} data-tip="Show every file again" data-kbd="Esc">Show all</button>
    </div>
  {/if}
{/if}

{#if stale}
  <div class="banner" role="status">
    <WifiOff size={16} strokeWidth={1.75} /><span><b>Can’t reach the server.</b> Showing the list from {ago(app.fetchedAt)}.</span>
    <button class="btn sm" onclick={() => refresh()} data-tip="Try again" aria-label="Try again"><RefreshCw size={14} /></button>
  </div>
{/if}

<!-- Keys are handled app-wide (App.svelte), so this grid needs no own key handler. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_click_events_have_key_events -->
<div bind:this={el} class="rows" class:grid={app.view === 'grid'} class:waiting={app.stale && app.slow} tabindex="0" role="grid" aria-label="Files in {baseName(app.path) || app.rootName}"
  aria-multiselectable="true" aria-rowcount={long ? app.items.length : undefined} aria-busy={app.loading} onpointerdown={down} onpointermove={moved} onpointerup={() => clearTimeout(hold)} onpointercancel={() => clearTimeout(hold)} onscroll={() => { clearTimeout(hold); if (long) top = el.scrollTop; }} ondragover={(e) => dragOver(e, folderAt(e))} ondragleave={() => (drag.over = null)} ondrop={(e) => dropOn(e, folderAt(e))} onclick={click} ondblclick={dbl} oncontextmenu={ctx}>
  {#if firstLoad && app.slow}
    {#each Array(8) as _, i (i)}<div class="row skel" aria-hidden="true"><span class="b s"></span><span class="b" style:width="{30 + ((i * 17) % 40)}%"></span></div>{/each}
  {:else if err && !stale && app.items.length === 0}
    <div class="empty">
      {#if err.offline}
        <WifiOff size={40} strokeWidth={1.25} />
        <h3>Can’t reach the server</h3>
        <p>Check that rs-copyparty is still running and you are on the same network.</p>
        <button class="btn primary" onclick={() => refresh()}><RefreshCw size={16} />Try again</button>
      {:else if err.code === 'login_required'}
        <Lock size={40} strokeWidth={1.25} />
        <h3>{app.path ? 'Sign in to open this folder' : 'Sign in to see your files'}</h3>
        <p>{app.path ? `${baseName(app.path)} isn’t shared with visitors.` : 'Nothing on this server is open to visitors.'}</p>
        <div class="two">
          <button class="btn primary" onclick={() => openSignIn(app.path ? `Sign in to open ${baseName(app.path)}.` : 'Sign in to see your files.')}><LogIn size={16} />Sign in</button>
          {#if app.path}<button class="btn" onclick={() => go(parent(app.path))}><CornerLeftUp size={16} />Go to {baseName(parent(app.path)) || app.rootName}</button>{/if}
        </div>
      {:else if err.code === 'forbidden'}
        <ShieldX size={40} strokeWidth={1.25} />
        <h3>{app.path ? 'Your account can’t open this folder' : 'Your account can’t open anything yet'}</h3>
        <p>You’re signed in as <b>{app.user}</b>. Ask the person who runs this server for access, or sign in as someone else.</p>
        <div class="two">
          {#if app.path}<button class="btn primary" onclick={() => go(parent(app.path))}><CornerLeftUp size={16} />Go to {baseName(parent(app.path)) || app.rootName}</button>{/if}
          <button class="btn" onclick={signOut}>Sign out</button>
        </div>
      {:else if err.code === 'get_only'}
        <Link2 size={40} strokeWidth={1.25} />
        <h3>This folder is link-only</h3>
        <p>Files here open with their exact link, but the folder can’t be listed. Ask the sender for the file’s link.</p>
        {#if app.path}<button class="btn" onclick={() => go(parent(app.path))}><CornerLeftUp size={16} />Go to {baseName(parent(app.path)) || app.rootName}</button>{/if}
      {:else if err.status === 404}
        <FolderX size={40} strokeWidth={1.25} />
        <h3>This folder doesn’t exist</h3>
        <p>It may have been moved or deleted, or the link has a typo.</p>
        <button class="btn primary" onclick={() => go(parent(app.path))}><CornerLeftUp size={16} />Go to {baseName(parent(app.path)) || app.rootName}</button>
      {:else}
        <FolderX size={40} strokeWidth={1.25} />
        <h3>Can’t open this folder</h3>
        <p>{err.message}</p>
        <button class="btn primary" onclick={() => refresh()}><RefreshCw size={16} />Try again</button>
      {/if}
    </div>
  {:else if !firstLoad && app.items.length === 0}
    <div class="empty">
      {#if app.uploadOnly}
        <FolderUp size={40} strokeWidth={1.25} />
        <h3>You can add files here</h3>
        <p>Drop them anywhere on this page. What is already inside stays hidden from you, and so do your files once they are uploaded.</p>
        {#if !app.readOnly}<button class="btn primary" onclick={pickFiles}><Upload size={16} />Upload files</button>{/if}
      {:else}
      <FolderOpen size={40} strokeWidth={1.25} />
      <h3>This folder is empty</h3>
      {#if app.readOnly}<p>{app.writeWhy}, so nothing can be added here.</p>
      {:else}<p>Drop files anywhere on this page, or upload them.</p>{/if}
      {/if}
      {#if app.path}<button class="btn" onclick={up}><CornerLeftUp size={16} />Back to {baseName(parent(app.path)) || app.rootName}</button>{/if}
    </div>
  {:else if app.view === 'list'}
    {#if before}<div class="gap" style:height="{before - seam}px"></div>{/if}
    {#each shown as it, k (it.name)}
      {@const i = first + k}
      {@const t = fileType(it)}
      {@const x = ext(it)}
      {@const s = size(it.size)}
      <!-- svelte-ignore a11y_interactive_supports_focus (the list owns focus; drag is a pointer extra, P pins by key) -->
      <div class="row" class:sel={app.sel.has(it.name)} class:cur={i === app.cur} data-i={i} role="row" aria-rowindex={long ? i + 1 : undefined} aria-selected={app.sel.has(it.name)}
        draggable={!shareId && !coarse && !it.mount} class:drop={it.kind === 'dir' && drag.over === join(app.path, it.name)} ondragstart={(e) => dragStart(e, i)} ondragend={dragEnd}>
        <span class="ico">{#if app.picking}<span class="tick" class:yes={app.sel.has(it.name)}>{#if app.sel.has(it.name)}<Check size={12} strokeWidth={3} />{/if}</span>{:else if it.mount}<HardDrive size={16} strokeWidth={1.75} class="ic-mount" />{:else}<FileIcon kind={t} />{/if}</span>
        <span class="name trunc" role="gridcell">{it.name}</span>
        <span class="type trunc" role="gridcell">{#if it.mount}Volume{:else}{typeName(t)}{#if x && x !== 'PDF'}<u>{x}</u>{/if}{/if}</span>
        <span class="size" role="gridcell">{#if it.kind === 'file'}{s.value}<u>{s.unit}</u>{/if}</span>
        <span class="time" role="gridcell" data-tip={it.mount ? undefined : exact(it.modified)}>{it.mount ? '' : ago(it.modified)}</span>
        <span class="acts">
          {#if it.kind === 'file'}<button class="btn sm" data-act="dl" data-tip="Download" data-kbd="D" aria-label="Download {it.name}" tabindex="-1"><Download size={16} strokeWidth={1.75} /></button>{/if}
          <button class="btn sm" data-act="more" data-tip="More actions" data-kbd="Shift F10" aria-label="More actions for {it.name}" tabindex="-1"><Ellipsis size={16} strokeWidth={1.75} /></button>
        </span>
      </div>
    {/each}
    {#if after}<div class="gap" style:height="{after - seam}px"></div>{/if}
  {:else}
    {#if before}<div class="gap" style:height="{before - seam}px"></div>{/if}
    {#each shown as it, k (it.name)}
      {@const i = first + k}
      {@const kd = kind(it)}
      <!-- svelte-ignore a11y_interactive_supports_focus (the list owns focus; drag is a pointer extra, P pins by key) -->
      <div class="tile" class:sel={app.sel.has(it.name)} class:cur={i === app.cur} data-i={i} role="row" aria-rowindex={long ? i + 1 : undefined} aria-selected={app.sel.has(it.name)}
        draggable={!shareId && !coarse && !it.mount} class:drop={it.kind === 'dir' && drag.over === join(app.path, it.name)} ondragstart={(e) => dragStart(e, i)} ondragend={dragEnd}>
        <div class="thumb">
          {#if app.picking}<span class="tick on" class:yes={app.sel.has(it.name)}>{#if app.sel.has(it.name)}<Check size={12} strokeWidth={3} />{/if}</span>{/if}
          {#if hasThumb(kd, it.name, app.info) && !bad.has(join(app.path, it.name))}
            <img src={thumbUrl(join(app.path, it.name), 320, it.modified)} alt="" loading="lazy" decoding="async" draggable="false"
              onerror={() => bad.add(join(app.path, it.name))} />
            {#if kd === 'video'}<span class="play" aria-hidden="true"><Play size={14} fill="currentColor" /></span>{/if}
          {:else if it.mount}<HardDrive size={40} strokeWidth={1.25} class="ic-mount" />{:else}<FileIcon kind={fileType(it)} size={40} />{/if}
        </div>
        <div class="name trunc">{it.name}</div>
        <div class="sub">{#if it.mount}Volume{:else}{it.kind === 'dir' ? 'Folder' : sizeText(it.size)} · <span data-tip={exact(it.modified)}>{ago(it.modified)}</span>{/if}</div>
      </div>
    {/each}
    {#if after}<div class="gap" style:height="{after - seam}px"></div>{/if}
  {/if}
</div>

<style>
  .cols { display: grid; grid-template-columns: 28px minmax(0, 1fr) 144px 88px 120px 76px; padding: 0 12px; margin: 8px 8px 0; height: 32px; align-items: center; font-size: 12.5px; color: var(--text3); }
  .cols button { display: flex; align-items: center; gap: 4px; height: 28px; border-radius: var(--r1); padding: 0 4px; margin-left: -4px; width: max-content; }
  .cols button:hover, .cols button.on { color: var(--text2); }
  .cols button:hover { color: var(--text); }
  .cols .num { justify-self: end; margin: 0 -4px 0 0; }

  .typehead { display: flex; align-items: center; gap: 4px; }
  .cols .funnel { margin: 0; width: 28px; justify-content: center; padding: 0; }
  .cols .funnel:hover { background: var(--hover); }
  .cols .funnel.lit { color: var(--accent); background: var(--accent-soft); }

  /* The filter is on: say so where the eye is, so nobody thinks files are gone. */
  .only { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: 4px 8px; padding: 4px 4px 4px 12px; border-radius: var(--r2); background: var(--raise); font-size: 12.5px; color: var(--text2); }
  .only b { color: var(--text); font-weight: 600; }
  .say { margin-right: 4px; }
  .tag { display: inline-flex; align-items: center; gap: 4px; height: 28px; padding: 0 6px 0 10px; border-radius: var(--r2); border: 1px solid var(--line2); color: var(--text); }
  .tag:hover { background: var(--hover); border-color: var(--text3); }
  .tag.clear { margin-left: auto; border-color: transparent; padding: 0 10px; color: var(--text2); }
  .tag.clear:hover { color: var(--text); }

  .chips { display: none; gap: 8px; padding: 8px 16px; border-bottom: 1px solid var(--line); flex: none; }
  .chips.always { display: flex; flex-wrap: wrap; }
  .chip { flex: none; height: 32px; padding: 0 12px; border-radius: 18px; border: 1px solid var(--line2); color: var(--text2); font-size: 13px; white-space: nowrap; }
  .chip span { color: var(--text3); margin-left: 4px; }
  .chip:hover { background: var(--hover); color: var(--text); }
  .chip[aria-pressed='true'] { background: var(--text); border-color: var(--text); color: var(--surface); font-weight: 600; }
  .chip[aria-pressed='true'] span { color: inherit; font-weight: 500; }
  @media (pointer: coarse) { .chip { height: 36px; } }

  .tick { width: 18px; height: 18px; display: grid; place-items: center; border: 1.5px solid var(--text3); border-radius: 50%; }
  .tick.yes { background: var(--accent); border-color: var(--accent); color: var(--on-accent); }
  .tick.on { position: absolute; z-index: 1; right: 8px; top: 8px; width: 22px; height: 22px; background: var(--surface); }
  .tick.on.yes { background: var(--accent); }
  .banner { display: flex; align-items: center; gap: 8px; margin: 8px 16px 0; padding: 6px 6px 6px 12px; border-radius: var(--r2); background: rgba(233, 180, 76, 0.1); color: var(--warn); font-size: 12.5px; }
  .banner span { flex: 1; color: var(--text2); }
  .banner b { color: var(--warn); font-weight: 600; }

  .rows.waiting { opacity: 0.6; transition: opacity 120ms; }
  .rows { overflow: auto; padding: 0 8px 96px; outline: none; position: relative; min-height: 0; }
  .row { display: grid; grid-template-columns: 28px minmax(0, 1fr) 144px 88px 120px 76px; align-items: center; height: 36px; padding: 0 12px; border-radius: var(--r2); user-select: none; }
  .row:hover { background: var(--hover); }
  .row.sel { background: var(--sel); }
  .row.drop, .tile.drop { background: var(--accent-soft); box-shadow: inset 0 0 0 1.5px var(--accent); }
  :global(.kb) .rows:focus .row.cur, :global(.kb) .rows:focus .tile.cur { box-shadow: inset 0 0 0 2px var(--accent); }
  .rows { -webkit-touch-callout: none; }
  @media (pointer: coarse) { .row { height: 48px; } .row .acts { opacity: 1; } .row .btn.sm { height: 40px; min-width: 36px; } .row [data-act='dl'] { display: none; } }
  .ico { display: flex; }
  .gap { grid-column: 1 / -1; }
  .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; padding-right: 12px; }
  .size, .time { justify-self: end; color: var(--text2); font-size: 12.5px; white-space: nowrap; }
  .type { color: var(--text2); font-size: 12.5px; padding-right: 8px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .type u { text-decoration: none; color: var(--text3); margin-left: 6px; }
  .size u { text-decoration: none; color: var(--text3); margin-left: 3px; }
  .acts { justify-self: end; display: flex; gap: 2px; opacity: 0; transition: opacity 90ms; }
  .row:hover .acts, .row.sel .acts, :global(.kb) .rows:focus .row.cur .acts { opacity: 1; }

  .skel .b { display: block; height: 10px; border-radius: 4px; background: var(--line); }
  .skel .b.s { width: 16px; height: 16px; }
  .skel { animation: breathe 1.2s ease-in-out infinite alternate; }
  @keyframes breathe { from { opacity: 0.5; } to { opacity: 1; } }

  /* Not enough room for the Type column (phone, tablet, details panel open): the chips take over. */
  @container files (max-width: 720px) {
    .cols, .row { grid-template-columns: 28px minmax(0, 1fr) 88px 120px 76px; }
    .typehead, .row .type, .only { display: none; }
    .chips, .chips.always { display: flex; flex-wrap: nowrap; overflow-x: auto; scrollbar-width: none; }
    .chips::-webkit-scrollbar { display: none; }
  }
  /* Phones: the name gets the room. Dates and the download button step aside (both stay in the menu and details). */
  @media (max-width: 560px) {
    .cols, .row { grid-template-columns: 28px minmax(0, 1fr) 72px 36px; }
    .cols .modified, .row .time, .row [data-act='dl'] { display: none; }
  }
  .rows.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(152px, 1fr)); gap: 8px; padding: 16px 16px 96px; align-content: start; }
  /* Phones: the last files can be scrolled out from under the small player. */
  @media (max-width: 760px) { .rows, .rows.grid { padding-bottom: calc(64px + min(var(--dock, 32px), 120px)); } }
  .tile { border-radius: var(--r3); padding: 6px; user-select: none; min-width: 0; }
  .tile:hover { background: var(--hover); }
  .tile.sel { background: var(--sel); }
  .thumb { height: 108px; border-radius: var(--r2); background: var(--raise); display: grid; place-items: center; overflow: hidden; }
  .thumb { position: relative; }
  .thumb img { width: 100%; height: 100%; object-fit: cover; }
  .play { position: absolute; left: 8px; bottom: 8px; width: 26px; height: 26px; border-radius: 50%; display: grid; place-items: center; background: rgba(0, 0, 0, 0.62); color: #fff; padding-left: 2px; }
  .tile .name { margin-top: 6px; font-size: 13px; padding: 0 2px; }
  .tile .sub { font-size: 12.5px; color: var(--text3); padding: 0 2px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

  .empty { display: grid; justify-items: center; text-align: center; padding: 80px 24px; color: var(--text2); grid-column: 1 / -1; }
  .empty :global(svg) { color: var(--text3); }
  .empty h3 { margin: 12px 0 4px; font-size: 15px; color: var(--text); font-weight: 600; }
  .empty p { margin: 0 0 16px; max-width: 420px; }
  .empty p b { color: var(--text); font-weight: 600; }
  .two { display: flex; gap: 8px; flex-wrap: wrap; justify-content: center; }
  :global(svg.ic-mount) { color: var(--accent); }
</style>
