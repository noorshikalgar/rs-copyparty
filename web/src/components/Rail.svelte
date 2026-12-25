<script lang="ts">
  import { HardDrive, Lock, Settings, Pin, LogIn, LogOut, PanelLeftClose, PanelLeftOpen, Folder, ChevronDown, Link2, Trash2, TriangleAlert } from '@lucide/svelte';
  import { openShares } from '../lib/share.svelte';
  import { pins, loadPins, groups, toggleSection, pinMenu, dragged, placePin } from '../lib/pins.svelte';
  import { app, go } from '../lib/state.svelte';
  import { sizeText } from '../lib/format';
  import { openSignIn, signOut, toggleRail } from '../lib/actions';
  import { openMenu, driveHelp, settings, trash } from '../lib/layers.svelte';
  import { canTrash } from '../lib/trash.svelte';
  import { pop } from '../lib/motion';

  const mini = $derived(app.rail === 'mini');
  const vol = $derived(app.volume);
  const space = $derived(vol && vol.total && vol.free != null ? { free: vol.free, total: vol.total, used: (vol.total - vol.free) / vol.total } : null);
  const low = $derived(!!vol?.low);
  const roTip = (name: string) =>
    !app.info?.accounts ? `${name} is read-only` : app.user ? `Your account can only view ${name}` : `Read-only for visitors. Sign in if you have more access.`;

  // Ring: r=11 in a 28px box. The track shows the empty part, the arc the used part.
  const R = 11;
  const C = 2 * Math.PI * R;

  // Storage card: opens beside the ring on hover or keyboard focus, after a short wait so passing the mouse by doesn't flash it.
  let card = $state<{ x: number; y: number } | null>(null);
  let t: ReturnType<typeof setTimeout> | undefined;
  function showCard(e: Event, wait = 250) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    clearTimeout(t);
    t = setTimeout(() => (card = { x: r.right + 10, y: r.bottom }), wait);
  }
  function hideCard() {
    clearTimeout(t);
    card = null;
  }

  $effect(() => {
    void app.user;
    if (app.info) loadPins();
  });
  const list = $derived(app.info ? groups(app.info.volumes) : []);

  // ----- drag a folder (or a pin) onto the sidebar: pin it / reorder -----
  // `at` is the pin under the pointer (line above or below it); with none, the pin goes at the end of `section`.
  let hint = $state<{ section: string | null; at: string | null; after: boolean } | null>(null);
  const secOf = (label: string) => (label === 'Pinned' || label === '' ? null : label);
  function over(e: DragEvent) {
    if (!dragged.item || mini) return;
    e.preventDefault();
    e.dataTransfer!.dropEffect = pins.list.some((p) => p.path === dragged.item!.path) ? 'move' : 'link';
    const el = (e.target as HTMLElement).closest<HTMLElement>('[data-pin], [data-sec]');
    if (el?.dataset.pin != null) {
      const r = el.getBoundingClientRect();
      hint = { section: el.dataset.sec || null, at: el.dataset.pin, after: e.clientY > r.top + r.height / 2 };
    } else hint = { section: el?.dataset.sec || null, at: null, after: true };
    if (hint.at === dragged.item.path) hint = { ...hint, at: null };
  }
  function leave(e: DragEvent) {
    if (!(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node)) hint = null;
  }
  function drop(e: DragEvent) {
    const d = dragged.item, h = hint;
    hint = null;
    if (!d || !h) return;
    e.preventDefault();
    let before = h.at;
    if (h.at && h.after) {
      const same = pins.list.filter((p) => p.section === h.section && p.path !== d.path);
      before = same[same.findIndex((p) => p.path === h.at) + 1]?.path ?? null;
    }
    placePin(d.path, d.name, h.section, before);
    dragged.item = null;
  }
  // A pin is "current" when it is the deepest match for the folder on screen (a volume match loses to a deeper pin).
  const curPin = $derived(
    pins.list.filter((p) => app.path === p.path || app.path.startsWith(p.path + '/')).sort((a, b) => b.path.length - a.path.length)[0]?.path,
  );
  function onPinMenu(e: MouseEvent, p: (typeof pins.list)[number]) {
    e.preventDefault();
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    pinMenu(p, e.detail === 0 ? r.right - 8 : e.clientX, e.detail === 0 ? r.bottom : e.clientY, { fromKey: e.detail === 0 });
  }

  function accountMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    openMenu([{ label: 'Your shared links', icon: Link2, run: () => openShares() }, { label: 'Connect as a drive', icon: HardDrive, run: () => (driveHelp.open = true) }, { label: `Sign out of ${app.user}`, icon: LogOut, run: signOut }], r.right + 8, r.top, { fromKey: e.detail === 0, flipY: r.bottom });
  }
</script>

<!-- Sun gradient for the brand icon's strokes (user-space units match the 24-unit icon grid). -->
<svg width="0" height="0" style="position:absolute" aria-hidden="true" focusable="false">
  <defs>
    <linearGradient id="rcp-sun" x1="2" y1="22" x2="22" y2="2" gradientUnits="userSpaceOnUse">
      <stop offset="0" style="stop-color: var(--logo-a)" />
      <stop offset="0.5" style="stop-color: var(--logo-b)" />
      <stop offset="1" style="stop-color: var(--logo-c)" />
    </linearGradient>
  </defs>
</svg>

<aside class="rail" class:mini class:dropping={!!hint} aria-label="Volumes" data-tip-side={mini ? 'right' : undefined}
  ondragover={over} ondragleave={leave} ondrop={drop}>
  <div class="brand">
    {#if mini}
      <button class="logo-btn" onclick={toggleRail} data-tip="Expand sidebar" data-kbd="[" aria-label="Expand sidebar">
        <span class="logo"><HardDrive size={14} strokeWidth={2.25} /></span>
        <span class="open"><PanelLeftOpen size={18} strokeWidth={1.75} /></span>
      </button>
    {:else}
      <span class="logo"><HardDrive size={14} strokeWidth={2.25} /></span>
      <span class="grow">rs-copyparty</span>
      <button class="btn sm" onclick={toggleRail} data-tip="Collapse sidebar" data-kbd="[" aria-label="Collapse sidebar"><PanelLeftClose size={16} strokeWidth={1.75} /></button>
    {/if}
  </div>

  {#if app.info}
    {#each list as g (g.label)}
    {@const label = g.label || 'Volumes'}
    {@const shut = pins.closed.includes(label)}
    {#if mini}<div class="rule" aria-hidden="true"></div>
    {:else}
      <button class="sec" data-sec={secOf(g.label) ?? ''} aria-expanded={!shut} onclick={() => toggleSection(label)} data-tip={shut ? `Show ${label}` : `Hide ${label}`}>
        <span class="grow">{label}</span><span class="chev" class:shut><ChevronDown size={14} strokeWidth={2} /></span>
      </button>
    {/if}
    {#if mini || !shut}
    {#each g.volumes as v (v.url)}
      {@const ro = !v.perms.write && (v.perms.read || v.perms.get)}
      <button class="nav-i" data-sec={secOf(g.label) ?? ''} aria-current={v.url === vol?.url && !curPin} onclick={() => go(v.url)}
        data-tip={mini ? (ro ? `${v.name} · Read-only` : v.name) : '/' + v.url} aria-label={mini ? v.name : undefined}>
        <span class="ic"><HardDrive size={16} strokeWidth={1.75} />{#if mini && ro}<i class="badge" aria-hidden="true"><Lock size={9} strokeWidth={2.75} /></i>{/if}</span>
        {#if !mini}
          <span class="grow">{v.name}</span>
          {#if ro}<span class="meta" data-tip={roTip(v.name)}><Lock size={13} strokeWidth={2} />Read-only</span>{/if}
        {/if}
      </button>
    {/each}
    {#each g.pins as p (p.path)}
      <button class="nav-i" data-pin={p.path} data-sec={p.section ?? ''} draggable={!mini}
        class:line-before={hint?.at === p.path && !hint.after} class:line-after={hint?.at === p.path && hint.after}
        ondragstart={(e) => { dragged.item = { path: p.path, name: p.name }; e.dataTransfer!.effectAllowed = 'move'; e.dataTransfer!.setData('text/plain', p.name); }}
        ondragend={() => { dragged.item = null; hint = null; }}
        aria-current={p.path === curPin} onclick={() => go(p.path)} oncontextmenu={(e) => onPinMenu(e, p)}
        data-tip={mini ? p.name : '/' + p.path} aria-label={mini ? p.name : undefined}>
        <span class="ic pin"><Folder size={16} strokeWidth={1.75} /></span>
        {#if !mini}<span class="grow trunc">{p.name}</span>{/if}
      </button>
    {/each}
    {#if hint && !hint.at && dragged.item && hint.section === secOf(g.label) && (g.label !== '' || !list.some((x) => x.label === 'Pinned'))}
      <div class="ph" aria-hidden="true"><Pin size={14} />{pins.list.some((p) => p.path === dragged.item?.path) ? 'Move' : 'Pin'} {dragged.item.name} here</div>
    {/if}
    {/if}
    {:else}
      {#if !mini}<p class="none">{app.user ? 'Your account has no volumes yet.' : 'Nothing is shared with visitors.'}</p>{/if}
    {/each}
  {:else}
    <div class="nav-i ghost" aria-hidden="true"><span class="bone"></span></div>
  {/if}

  <div class="foot">
    {#if app.info?.accounts}
      {#if app.user}
        {#if mini}
          <button class="nav-i" onclick={accountMenu} data-tip="Signed in as {app.user}" aria-label="Account: {app.user}" aria-haspopup="menu">
            <span class="ic"><span class="avatar">{app.user.slice(0, 1).toUpperCase()}</span></span>
          </button>
        {:else}
          <div class="who">
            <span class="avatar" aria-hidden="true">{app.user.slice(0, 1).toUpperCase()}</span>
            <span class="grow" data-tip="Signed in as {app.user}">{app.user}</span>
            <button class="btn sm" onclick={() => openShares()} data-tip="Your shared links" aria-label="Your shared links"><Link2 size={16} strokeWidth={1.75} /></button>
            <button class="btn sm" onclick={signOut} data-tip="Sign out" aria-label="Sign out"><LogOut size={16} strokeWidth={1.75} /></button>
          </div>
        {/if}
      {:else}
        <button class="nav-i" onclick={() => openSignIn()} data-tip={mini ? 'Sign in' : 'Sign in to see your folders and upload'} aria-label={mini ? 'Sign in' : undefined}>
          <span class="ic"><LogIn size={16} strokeWidth={1.75} /></span>{#if !mini}<span class="grow">Sign in</span>{/if}
        </button>
      {/if}
    {/if}
    {#if canTrash()}
      <button class="nav-i" onclick={() => (trash.open = true)} data-tip={mini ? 'Trash' : 'Restore or remove what was deleted'} aria-label={mini ? 'Trash' : undefined}>
        <span class="ic"><Trash2 size={16} strokeWidth={1.75} /></span>
        {#if !mini}<span class="grow">Trash</span>{/if}
      </button>
    {/if}
    <button class="nav-i" onclick={() => (settings.open = true)} data-tip={mini ? 'Settings' : 'Theme, view and links'} data-kbd=","
      aria-label={mini ? 'Settings' : undefined}>
      <span class="ic"><Settings size={16} strokeWidth={1.75} /></span>
      {#if !mini}<span class="grow">Settings</span>{/if}
    </button>

    {#if space && vol}
      {#if mini}
        <button class="ring" class:low onmouseenter={showCard} onmouseleave={hideCard} onfocus={(e) => showCard(e, 0)} onblur={hideCard}
          aria-label="{sizeText(space.free)} free of {sizeText(space.total)} on the disk holding {vol.name}">
          <svg viewBox="0 0 28 28" width="28" height="28" aria-hidden="true">
            <circle class="track" cx="14" cy="14" r={R} />
            <circle class="arc" cx="14" cy="14" r={R} stroke-dasharray="{C * space.used} {C}" />
          </svg>
        </button>
      {:else}
        <div class="storage" data-tip="{sizeText(space.total - space.free)} used of {sizeText(space.total)} on the disk holding {vol.name}">
          <div class="row1"><span class:lowt={low}>{#if low}<TriangleAlert size={13} />{/if}<b>{sizeText(space.free)}</b> free</span><span>of {sizeText(space.total)}</span></div>
          <div class="bar" class:low><i style:width="{Math.round(space.used * 100)}%"></i></div>
        </div>
      {/if}
    {/if}
  </div>
</aside>

{#if card && space && vol && mini}
  <div class="scard card" role="tooltip" style:left="{card.x}px" style:bottom="{innerHeight - card.y}px" in:pop={{ scale: 0.96 }} out:pop={{ out: true, scale: 0.96 }}>
    <div class="h"><HardDrive size={14} strokeWidth={1.75} />{vol.name}</div>
    <div class="big"><b>{sizeText(space.free)}</b> free</div>
    <div class="bar" class:low><i style:width="{Math.round(space.used * 100)}%"></i></div>
    <div class="rows2">
      <span>Used</span><span>{sizeText(space.total - space.free)} · {Math.round(space.used * 100)}%</span>
      <span>Disk size</span><span>{sizeText(space.total)}</span>
    </div>
    {#if low}<div class="warn">This disk is nearly full.</div>{/if}
  </div>
{/if}

<style>
  .rail { display: flex; flex-direction: column; gap: 2px; padding: 12px 8px; border-right: 1px solid var(--line); min-height: 0; overflow: hidden auto; white-space: nowrap; }
  .brand { display: flex; align-items: center; gap: 8px; padding: 0 0 12px 8px; height: 40px; font-weight: 600; letter-spacing: -0.01em; }
  /* Brand mark: a tile with a quiet border; the drive icon carries the theme's logo gradient (--logo-a/b/c). */
  .logo {
    width: 24px; height: 24px; border-radius: 7px; flex: none; display: grid; place-items: center;
    background: var(--logo-tile); border: 1px solid var(--logo-edge);
  }
  .logo :global(svg) { stroke: url(#rcp-sun); filter: drop-shadow(0 0 1.5px color-mix(in srgb, var(--logo-b) 45%, transparent)); }
  .grow { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sec { display: flex; align-items: center; width: 100%; font-size: 12.5px; font-weight: 600; color: var(--text3); padding: 14px 8px 6px; text-transform: uppercase; letter-spacing: 0.04em; text-align: left; border-radius: var(--r2); flex: none; }
  .sec:hover { color: var(--text2); }
  .sec:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  .chev { display: grid; opacity: 0; transition: rotate 0.15s, opacity 0.15s; }
  .sec:hover .chev, .sec:focus-visible .chev, .chev.shut { opacity: 1; }
  .chev.shut { rotate: -90deg; }
  .line-before { box-shadow: inset 0 2px 0 var(--accent); }
  .line-after { box-shadow: inset 0 -2px 0 var(--accent); }
  .ph { display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 10px; margin: 2px 0; border-radius: var(--r2); border: 1px dashed var(--accent); color: var(--text); font-size: 13px; background: var(--accent-soft); }
  .ph :global(svg) { color: var(--accent); }
  .ic.pin { color: var(--folder, var(--text2)); }
  .trunc { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  @media (prefers-reduced-motion: reduce) { .chev { transition: none; } }
  .rule { height: 1px; background: var(--line); margin: 4px 6px 8px; }
  .nav-i { display: flex; align-items: center; gap: 10px; height: 32px; padding: 0 8px; border-radius: var(--r2); color: var(--text2); text-align: left; width: 100%; flex: none; }
  .nav-i:hover { background: var(--hover); color: var(--text); }
  .nav-i[aria-current='true'] { background: var(--raise); color: var(--text); }
  .ic { position: relative; display: grid; place-items: center; width: 16px; flex: none; }
  .meta { font-size: 12.5px; color: var(--text3); display: flex; gap: 4px; align-items: center; }
  .ghost:hover { background: none; }
  .bone { height: 10px; width: 60%; border-radius: 4px; background: var(--line); }
  .none { margin: 0; padding: 4px 8px; font-size: 12.5px; color: var(--text3); white-space: normal; }
  .foot { margin-top: auto; display: flex; flex-direction: column; gap: 2px; padding-top: 8px; border-top: 1px solid var(--line); }
  .who { display: flex; align-items: center; gap: 10px; height: 36px; padding: 0 2px 0 6px; color: var(--text); }
  .avatar { width: 22px; height: 22px; border-radius: 50%; background: var(--accent-soft); color: var(--accent); display: grid; place-items: center; font-size: 12.5px; font-weight: 600; flex: none; }
  .storage { padding: 8px 8px 4px; }
  .row1 { display: flex; justify-content: space-between; font-size: 12.5px; color: var(--text3); gap: 8px; }
  .row1 b { color: var(--text); font-weight: 500; }
  .bar { height: 4px; border-radius: 2px; background: var(--line); overflow: hidden; margin-top: 8px; }
  .bar > i { display: block; height: 100%; background: var(--text3); border-radius: 2px; }
  .bar.low > i { background: var(--warn); }
  .lowt { display: inline-flex; align-items: center; gap: 5px; }
  .lowt :global(svg) { color: var(--warn); }

  /* ----- icons only ----- */
  .mini { padding: 12px 8px; align-items: center; }
  .mini .brand { padding: 0 0 12px; justify-content: center; }
  .logo-btn { width: 32px; height: 32px; border-radius: var(--r2); display: grid; place-items: center; color: var(--text2); }
  .logo-btn > * { grid-area: 1 / 1; transition: opacity 90ms; }
  .logo-btn .open { opacity: 0; }
  .logo-btn:hover, .logo-btn:focus-visible { background: var(--hover); }
  .logo-btn:hover .logo, .logo-btn:focus-visible .logo { opacity: 0; }
  .logo-btn:hover .open, .logo-btn:focus-visible .open { opacity: 1; }
  .mini .rule { width: 24px; }
  .mini .nav-i { width: 40px; height: 36px; padding: 0; justify-content: center; }
  .mini .foot { width: 100%; align-items: center; }
  .mini .avatar { width: 22px; height: 22px; }
  .mini .ic:has(.avatar) { width: 22px; }
  .badge { position: absolute; right: -5px; bottom: -4px; width: 12px; height: 12px; border-radius: 50%; background: var(--bg); color: var(--text3); display: grid; place-items: center; font-style: normal; }
  .ring { width: 40px; height: 40px; display: grid; place-items: center; border-radius: var(--r2); margin-top: 4px; }
  .ring:hover, .ring:focus-visible { background: var(--hover); }
  .ring svg { rotate: -90deg; }
  .ring circle { fill: none; stroke-width: 3; }
  .track { stroke: var(--line2); }
  .arc { stroke: var(--text2); stroke-linecap: round; transition: stroke-dasharray 300ms; }
  .ring.low .arc { stroke: var(--warn); }
  @media (prefers-reduced-motion: reduce) { .arc { transition: none; } }

  /* ----- storage card ----- */
  .scard { position: fixed; z-index: 90; width: 220px; padding: 12px; pointer-events: none; transform-origin: left bottom; }
  .scard .h { display: flex; align-items: center; gap: 6px; font-size: 12.5px; color: var(--text3); }
  .scard .big { margin-top: 6px; font-size: 13px; color: var(--text2); }
  .scard .big b { font-size: 18px; font-weight: 600; color: var(--text); letter-spacing: -0.01em; margin-right: 2px; }
  .rows2 { display: grid; grid-template-columns: auto 1fr; gap: 4px 12px; margin-top: 10px; font-size: 12.5px; color: var(--text3); }
  .rows2 span:nth-child(even) { text-align: right; color: var(--text2); }
  .warn { margin-top: 8px; font-size: 12.5px; color: var(--warn); }
</style>
