<script lang="ts">
  import { HardDrive, Lock, Sun, Moon, Skull, LogIn, LogOut, PanelLeftClose, PanelLeftOpen } from '@lucide/svelte';
  import { app, go } from '../lib/state.svelte';
  import { sizeText } from '../lib/format';
  import { openSignIn, signOut, toggleRail } from '../lib/actions';
  import { openMenu } from '../lib/layers.svelte';
  import { pop } from '../lib/motion';

  let { onTheme, theme }: { onTheme: () => void; theme: 'dark' | 'light' | 'black' } = $props();
  const THEMES = { dark: { name: 'Dark', icon: Moon }, black: { name: 'Black metal', icon: Skull }, light: { name: 'Light', icon: Sun } };
  const next = $derived(theme === 'dark' ? 'black' : theme === 'black' ? 'light' : 'dark');
  const ThemeIcon = $derived(THEMES[theme].icon);
  const mini = $derived(app.rail === 'mini');
  const vol = $derived(app.volume);
  const space = $derived(vol && vol.total && vol.free != null ? { free: vol.free, total: vol.total, used: (vol.total - vol.free) / vol.total } : null);
  const low = $derived(!!space && space.free / space.total < 0.1);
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

  function accountMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    openMenu([{ label: `Sign out of ${app.user}`, icon: LogOut, run: signOut }], r.right + 8, r.top, { fromKey: e.detail === 0, flipY: r.bottom });
  }
</script>

<!-- Sun gradient for the brand icon's strokes (user-space units match the 24-unit icon grid). -->
<svg width="0" height="0" style="position:absolute" aria-hidden="true" focusable="false">
  <defs>
    <linearGradient id="rcp-sun" x1="2" y1="22" x2="22" y2="2" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#ff5f1f" />
      <stop offset="0.5" stop-color="#ff9f1c" />
      <stop offset="1" stop-color="#ffd84d" />
    </linearGradient>
  </defs>
</svg>

<aside class="rail" class:mini aria-label="Volumes" data-tip-side={mini ? 'right' : undefined}>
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

  {#if mini}<div class="rule" aria-hidden="true"></div>{:else}<div class="sec">Volumes</div>{/if}
  {#if app.info}
    {#each app.info.volumes as v (v.url)}
      {@const ro = !v.perms.write && (v.perms.read || v.perms.get)}
      <button class="nav-i" aria-current={v.url === vol?.url} onclick={() => go(v.url)}
        data-tip={mini ? (ro ? `${v.name} · Read-only` : v.name) : '/' + v.url} aria-label={mini ? v.name : undefined}>
        <span class="ic"><HardDrive size={16} strokeWidth={1.75} />{#if mini && ro}<i class="badge" aria-hidden="true"><Lock size={9} strokeWidth={2.75} /></i>{/if}</span>
        {#if !mini}
          <span class="grow">{v.name}</span>
          {#if ro}<span class="meta" data-tip={roTip(v.name)}><Lock size={13} strokeWidth={2} />Read-only</span>{/if}
        {/if}
      </button>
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
            <button class="btn sm" onclick={signOut} data-tip="Sign out" aria-label="Sign out"><LogOut size={16} strokeWidth={1.75} /></button>
          </div>
        {/if}
      {:else}
        <button class="nav-i" onclick={() => openSignIn()} data-tip={mini ? 'Sign in' : 'Sign in to see your folders and upload'} aria-label={mini ? 'Sign in' : undefined}>
          <span class="ic"><LogIn size={16} strokeWidth={1.75} /></span>{#if !mini}<span class="grow">Sign in</span>{/if}
        </button>
      {/if}
    {/if}
    <button class="nav-i" onclick={onTheme} data-tip="Switch to {THEMES[next].name.toLowerCase()} theme"
      aria-label="{THEMES[theme].name} theme, switch to {THEMES[next].name.toLowerCase()}">
      <span class="ic"><ThemeIcon size={16} strokeWidth={1.75} /></span>
      {#if !mini}<span class="grow">{THEMES[theme].name} theme</span>{/if}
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
          <div class="row1"><span><b>{sizeText(space.free)}</b> free</span><span>of {sizeText(space.total)}</span></div>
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
    {#if low}<div class="warn">Less than 10% left on this disk.</div>{/if}
  </div>
{/if}

<style>
  .rail { display: flex; flex-direction: column; gap: 2px; padding: 12px 8px; border-right: 1px solid var(--line); min-height: 0; overflow: hidden auto; white-space: nowrap; }
  .brand { display: flex; align-items: center; gap: 8px; padding: 0 0 12px 8px; height: 40px; font-weight: 600; letter-spacing: -0.01em; }
  /* Brand mark, the same in every theme: a plain dark tile with a quiet border; only the drive icon carries
     the sun gradient (deep orange → amber → yellow) and a faint glow. */
  .logo {
    width: 24px; height: 24px; border-radius: 7px; flex: none; display: grid; place-items: center;
    background: #0b0b0c; border: 1px solid #2c2a28;
  }
  /* Black metal only: the tile border burns from deep red to red-orange, with a low warm glow. */
  :global([data-theme='black']) .logo {
    border-color: transparent;
    background: linear-gradient(#0b0b0c, #0b0b0c) padding-box, linear-gradient(135deg, #7a0a0a, #c4161c 45%, #ff5a1f) border-box;
    box-shadow: 0 0 5px rgba(196, 22, 28, 0.45), 0 0 12px rgba(255, 90, 31, 0.18);
  }
  .logo :global(svg) { stroke: url(#rcp-sun); filter: drop-shadow(0 0 1.5px rgba(255, 159, 28, 0.35)); }
  .grow { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sec { font-size: 12.5px; font-weight: 600; color: var(--text3); padding: 16px 8px 6px; text-transform: uppercase; letter-spacing: 0.04em; }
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
