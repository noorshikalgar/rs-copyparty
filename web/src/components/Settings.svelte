<script lang="ts">
  // Settings. Left: sections (click scrolls, scrolling highlights). Right: rows of label + hint | control.
  // Every control has the same width so they line up; on/off is a switch, 2-way choices are icon segments.
  // Choices apply at once and are remembered in this browser; there is no Save button.
  import {
    Settings as Gear, X, Check, Copy, TriangleAlert, Monitor, Link2, HardDrive, ShieldCheck, ChevronRight,
    Palette, FolderOpen, Info, List, LayoutGrid, Square, LayoutDashboard, PanelLeft, PanelLeftClose,
  } from '@lucide/svelte';
  import type { Component } from 'svelte';
  import { settings, driveHelp } from '../lib/layers.svelte';
  import { app } from '../lib/state.svelte';
  import { shareId } from '../lib/api';
  import { openShares } from '../lib/share.svelte';
  import { themes, BUILTIN, userId, TEMPLATE, type UserTheme } from '../lib/themes.svelte';
  import { copyText } from '../lib/clipboard';
  import { pop, fade } from '../lib/motion';

  let { onClose }: { onClose: () => void } = $props();
  let box = $state<HTMLDivElement>();
  let body = $state<HTMLDivElement>();
  let copied = $state(false);
  let here = $state('appearance');

  // Preview colours of the built-ins (from app.css): bg, surface, text, dim text, accent, logo from, logo to.
  const PV: Record<string, string[]> = {
    black: ['#000000', '#050505', '#ebe5d6', '#8f887a', '#e63946', '#7a0a0a', '#ff5a1f'],
    dark: ['#0e0f11', '#141518', '#ececee', '#979aa2', '#5d9bff', '#1e3a8a', '#7dd3fc'],
    light: ['#efefec', '#ffffff', '#18191c', '#5f626a', '#2563d9', '#1d4ed8', '#0ea5e9'],
  };
  function userPv(t: UserTheme): string[] {
    const b = PV[t.base], c = t.colors;
    return [c.bg ?? b[0], c.surface ?? b[1], c.text ?? b[2], c.text3 ?? b[3], c.accent ?? b[4], t.logo[0] ?? b[5], t.logo.at(-1) ?? b[6]];
  }
  const cards = $derived([
    ...BUILTIN.map((b) => ({ pref: b.id as string, name: b.name, sub: 'Built in', pv: PV[b.id], warnings: [] as string[] })),
    ...themes.user.map((t) => ({ pref: userId(t.id), name: t.name, sub: 'Your theme', pv: userPv(t), warnings: t.warnings })),
  ]);
  const admin = $derived(!!app.info?.volumes.some((v) => v.perms.admin));
  const dav = $derived(!shareId && !!app.info?.features.includes('dav'));
  const links = $derived(!shareId && (!!app.user || dav));
  const SECTIONS = $derived(
    [
      { id: 'appearance', label: 'Appearance', icon: Palette },
      { id: 'files', label: 'Files', icon: FolderOpen },
      ...(links ? [{ id: 'links', label: 'Links & drive', icon: Link2 }] : []),
      { id: 'about', label: 'About', icon: Info },
    ] as { id: string; label: string; icon: Component<any> }[],
  );

  $effect(() => {
    if (!settings.open) return;
    here = 'appearance';
    queueMicrotask(() => box?.querySelector<HTMLElement>('.themes [aria-checked="true"]')?.focus());
  });
  function close() {
    settings.open = false;
    onClose();
  }
  function set<K extends 'theme' | 'view' | 'layout' | 'rail' | 'details'>(k: K, v: (typeof app)[K]) {
    app[k] = v;
    app.savePrefs();
  }
  function jump(id: string) {
    here = id;
    body?.querySelector(`#st-${id}`)?.scrollIntoView({ behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth', block: 'start' });
  }
  /** Highlight the section whose heading is nearest the top. */
  function spy() {
    if (!body) return;
    const top = body.getBoundingClientRect().top;
    let cur = SECTIONS[0].id;
    for (const s of SECTIONS) {
      const el = body.querySelector(`#st-${s.id}`);
      if (el && el.getBoundingClientRect().top - top < 80) cur = s.id;
    }
    if (body.scrollTop + body.clientHeight >= body.scrollHeight - 4) cur = SECTIONS.at(-1)!.id;
    here = cur;
  }
  async function copy() {
    if (await copyText(TEMPLATE)) {
      copied = true;
      setTimeout(() => (copied = false), 1600);
    }
  }
  function then(f: () => void) {
    settings.open = false;
    f();
  }
  /** Arrow keys move within a radio group, like native radios. */
  function radios(e: KeyboardEvent) {
    const dir = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!dir) return;
    const all = [...(e.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>('[role=radio]')];
    const i = all.indexOf(document.activeElement as HTMLButtonElement);
    const n = all[(i + dir + all.length) % all.length];
    e.preventDefault();
    n.focus();
    n.click();
  }
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape') { e.preventDefault(); close(); }
  }
</script>

{#snippet seg(label: string, hint: string, k: 'view' | 'layout' | 'rail', opts: [string, string, Component<any>][])}
  <div class="row">
    <div class="txt"><span class="lbl" id="lbl-{k}">{label}</span><span class="hint">{hint}</span></div>
    <div class="seg" role="radiogroup" aria-labelledby="lbl-{k}" tabindex="-1" onkeydown={radios}>
      {#each opts as [v, name, Icon] (v)}
        <button role="radio" aria-checked={app[k] === v} tabindex={app[k] === v ? 0 : -1} onclick={() => set(k, v as never)}>
          <Icon size={15} strokeWidth={1.75} />{name}
        </button>
      {/each}
    </div>
  </div>
{/snippet}

{#if settings.open}
  <div class="scrim" onclick={close} role="presentation" in:fade out:fade={{ out: true }}></div>
  <div class="dlg card" bind:this={box} role="dialog" aria-modal="true" aria-labelledby="st-h" tabindex="-1" onkeydown={key} in:pop={{ y: 8 }} out:pop={{ out: true, y: 8 }}>
    <nav class="side" aria-label="Settings sections">
      <h2 id="st-h"><Gear size={17} strokeWidth={1.75} />Settings</h2>
      {#each SECTIONS as s (s.id)}
        <button class="nav" aria-current={here === s.id ? 'true' : undefined} onclick={() => jump(s.id)}><s.icon size={16} strokeWidth={1.75} />{s.label}</button>
      {/each}
      <p class="saved">Saved in this browser</p>
    </nav>

    <div class="main">
      <button class="btn sm x" onclick={close} data-tip="Close" data-kbd="Esc" aria-label="Close"><X size={16} /></button>
      <div class="body" bind:this={body} onscroll={spy}>
        <section id="st-appearance" aria-labelledby="h-appearance">
          <h3 id="h-appearance">Appearance</h3>
          <span class="lbl" id="st-theme">Theme</span>
          <div class="themes" role="radiogroup" aria-labelledby="st-theme" tabindex="-1" onkeydown={radios}>
            <button role="radio" class="th" aria-checked={app.theme === 'system'} tabindex={app.theme === 'system' ? 0 : -1} onclick={() => set('theme', 'system')}>
              <span class="pv sys" aria-hidden="true"><span style:background={PV.light[1]}></span><span style:background={PV.dark[1]}></span><Monitor size={18} /></span>
              <span class="tn">System</span><span class="td">Follows your device</span>
              {#if app.theme === 'system'}<span class="tick" aria-hidden="true"><Check size={12} strokeWidth={3} /></span>{/if}
            </button>
            {#each cards as c (c.pref)}
              {@const [bg, surface, text, text3, accent, la, lc] = c.pv}
              <button role="radio" class="th" aria-checked={app.theme === c.pref} tabindex={app.theme === c.pref ? 0 : -1} onclick={() => set('theme', c.pref)}>
                <span class="pv" style:background={bg} aria-hidden="true">
                  <span class="pv-rail"><i class="pv-logo" style:background="linear-gradient(45deg, {la}, {lc})"></i></span>
                  <span class="pv-main" style:background={surface}>
                    <i style:background={text} style:width="62%"></i><i style:background={text3} style:width="44%"></i><i style:background={text3} style:width="52%"></i>
                    <b style:background={accent}></b>
                  </span>
                </span>
                <span class="tn">{c.name}</span>
                {#if c.warnings.length}<span class="td warn"><TriangleAlert size={12} />{c.warnings.length} {c.warnings.length === 1 ? 'issue' : 'issues'}</span>
                {:else}<span class="td">{c.sub}</span>{/if}
                {#if app.theme === c.pref}<span class="tick" aria-hidden="true"><Check size={12} strokeWidth={3} /></span>{/if}
              </button>
            {/each}
          </div>
          {#each cards.filter((c) => c.warnings.length && app.theme === c.pref) as c (c.pref)}
            <ul class="warns" aria-label="Issues in {c.name}">
              {#each c.warnings as w (w)}<li><TriangleAlert size={13} /><span>{w}</span></li>{/each}
            </ul>
          {/each}
          <details>
            <summary><ChevronRight size={14} />Make your own theme</summary>
            <p class="note">Save a small <code>.toml</code> file in the <code>themes</code> folder beside the server's config (Docker: <code>/config/themes</code>), then reload this page. Text colours that would be hard to read are replaced, and the reason shows here.</p>
            <div class="code">
              <pre>{TEMPLATE}</pre>
              <button class="btn sm" onclick={copy} aria-label="Copy the example theme">{#if copied}<Check size={15} />Copied{:else}<Copy size={15} />Copy{/if}</button>
            </div>
          </details>
        </section>

        <section id="st-files" aria-labelledby="h-files">
          <h3 id="h-files">Files</h3>
          <div class="group">
            {@render seg('Files as', 'How folders are shown', 'view', [['list', 'List', List], ['grid', 'Grid', LayoutGrid]])}
            {@render seg('Layout', 'Flat panes, or floating islands', 'layout', [['flat', 'Flat', Square], ['islands', 'Islands', LayoutDashboard]])}
            {#if !shareId}{@render seg('Sidebar', 'Full width, or icons only', 'rail', [['full', 'Full', PanelLeft], ['mini', 'Icons', PanelLeftClose]])}{/if}
            <div class="row">
              <div class="txt"><span class="lbl" id="lbl-det">Details panel</span><span class="hint">Shows the selected item on the right</span></div>
              <button class="switch" role="switch" aria-checked={app.details} aria-labelledby="lbl-det" onclick={() => set('details', !app.details)}><i></i></button>
            </div>
          </div>
        </section>

        {#if links}
          <section id="st-links" aria-labelledby="h-links">
            <h3 id="h-links">Links & drive</h3>
            <div class="group">
              {#if app.user}<button class="row go" onclick={() => then(() => openShares())}><span class="txt"><span class="lbl"><Link2 size={15} />Your shared links</span><span class="hint">See, copy or remove the links you made</span></span><ChevronRight size={16} /></button>{/if}
              {#if admin}<button class="row go" onclick={() => then(() => openShares(true))}><span class="txt"><span class="lbl"><ShieldCheck size={15} />All shared links on your volumes</span><span class="hint">Links anyone made where you are admin</span></span><ChevronRight size={16} /></button>{/if}
              {#if dav}<button class="row go" onclick={() => then(() => (driveHelp.open = true))}><span class="txt"><span class="lbl"><HardDrive size={15} />Connect as a drive</span><span class="hint">Open these folders in Explorer or Finder</span></span><ChevronRight size={16} /></button>{/if}
            </div>
          </section>
        {/if}

        <section id="st-about" aria-labelledby="h-about">
          <h3 id="h-about">About</h3>
          <div class="group">
            <div class="row"><div class="txt"><span class="lbl">rs-copyparty</span><span class="hint">Version {app.info?.version ?? '–'}</span></div></div>
            <div class="row"><div class="txt"><span class="lbl">Inspired by copyparty</span><span class="hint">The Python file server by 9001</span></div><a class="ext" href="https://github.com/9001/copyparty" target="_blank" rel="noreferrer">Visit ↗</a></div>
            <div class="row"><div class="txt"><span class="lbl">Keyboard</span><span class="hint"><kbd>,</kbd> opens this · <kbd>Ctrl K</kbd> runs any action</span></div></div>
          </div>
        </section>
      </div>
    </div>
  </div>
{/if}

<style>
  .dlg { position: fixed; left: 50%; top: 50%; translate: -50% -50%; width: min(820px, calc(100vw - 32px)); height: min(600px, calc(100vh - 48px)); z-index: 85; outline: none;
    display: grid; grid-template-columns: 200px minmax(0, 1fr); overflow: hidden; padding: 0; }
  /* ----- left: sections ----- */
  .side { display: flex; flex-direction: column; gap: 2px; padding: 16px 10px; border-right: 1px solid var(--line); background: var(--raise); }
  h2 { margin: 0 0 12px; padding: 0 8px; font-size: 15px; font-weight: 600; display: flex; gap: 8px; align-items: center; height: 28px; }
  h2 :global(svg) { color: var(--accent); }
  .nav { display: flex; align-items: center; gap: 10px; height: 34px; padding: 0 10px; border-radius: var(--r2); font-size: 13.5px; color: var(--text2); text-align: left; }
  .nav :global(svg) { color: var(--text3); }
  .nav:hover { background: var(--hover); color: var(--text); }
  .nav[aria-current='true'] { background: var(--surface); color: var(--text); font-weight: 600; box-shadow: 0 0 0 1px var(--line2); }
  .nav[aria-current='true'] :global(svg) { color: var(--accent); }
  .nav:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  .saved { margin: auto 0 0; padding: 0 10px; font-size: 12.5px; color: var(--text3); }
  /* ----- right: content ----- */
  .main { position: relative; min-height: 0; display: flex; }
  .x { position: absolute; top: 12px; right: 12px; z-index: 2; }
  .body { flex: 1; overflow: auto; padding: 18px 28px 28px; scroll-behavior: smooth; }
  section { display: grid; gap: 12px; padding-bottom: 28px; }
  section + section { padding-top: 4px; }
  h3 { margin: 0; font-size: 17px; font-weight: 650; letter-spacing: -0.01em; height: 28px; display: flex; align-items: center; }
  .lbl { font-size: 13.5px; font-weight: 500; color: var(--text); display: inline-flex; align-items: center; gap: 8px; }
  .lbl :global(svg) { color: var(--text3); }
  .hint { font-size: 12.5px; color: var(--text3); }
  /* Rows grouped in one rounded box, hairlines between: label + hint left, control right. */
  .group { border: 1px solid var(--line2); border-radius: var(--r3); overflow: hidden; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 16px; min-height: 58px; padding: 10px 14px; width: 100%; text-align: left; }
  .row + .row { border-top: 1px solid var(--line); }
  .txt { display: grid; gap: 2px; min-width: 0; }
  /* One width for every control, so they form a column. */
  .seg { flex: none; }
  .seg { display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; width: 200px; padding: 3px; gap: 2px; border-radius: var(--r2); background: var(--bg); border: 1px solid var(--line2); }
  .seg button { display: flex; align-items: center; justify-content: center; gap: 6px; height: 28px; border-radius: calc(var(--r2) - 2px); font-size: 13px; color: var(--text3); transition: background 0.12s, color 0.12s; }
  .seg button:hover { color: var(--text); }
  .seg button[aria-checked='true'] { background: var(--raise); color: var(--text); font-weight: 600; box-shadow: 0 0 0 1px var(--line2), 0 1px 2px rgba(0, 0, 0, 0.25); }
  .seg button[aria-checked='true'] :global(svg) { color: var(--accent); }
  .seg button:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
  /* Switch: right-aligned under the segments' right edge. */
  .switch { flex: none; width: 40px; height: 22px; border-radius: 11px; background: var(--line2); position: relative; transition: background 0.15s; margin-right: 0; }
  .switch i { position: absolute; top: 3px; left: 3px; width: 16px; height: 16px; border-radius: 50%; background: var(--text); transition: translate 0.15s; box-shadow: 0 1px 2px rgba(0, 0, 0, 0.4); }
  .switch[aria-checked='true'] { background: var(--accent); }
  .switch[aria-checked='true'] i { translate: 18px 0; background: var(--on-accent); }
  .switch:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .go:hover { background: var(--hover); }
  .go > :global(svg) { color: var(--text3); flex: none; }
  .go:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  .ext { font-size: 13px; color: var(--text2); text-decoration: none; padding: 4px 8px; border-radius: var(--r1); }
  .ext:hover { color: var(--text); background: var(--hover); }
  /* ----- themes ----- */
  .themes { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); grid-auto-rows: 1fr; gap: 10px; }
  .th { position: relative; display: grid; grid-template-rows: auto auto auto; align-content: start; gap: 2px; padding: 6px 6px 10px; border-radius: var(--r3); border: 1px solid var(--line2); text-align: left; transition: border-color 0.12s; }
  .th:hover { border-color: var(--text3); }
  .th[aria-checked='true'] { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); }
  .th:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .tick { position: absolute; top: 10px; right: 10px; width: 18px; height: 18px; border-radius: 50%; display: grid; place-items: center; background: var(--accent); color: var(--on-accent); }
  .pv { height: 66px; margin-bottom: 6px; border-radius: var(--r2); display: flex; gap: 4px; padding: 5px; overflow: hidden; border: 1px solid rgba(128, 128, 128, 0.25); }
  .pv-rail { width: 16px; display: grid; align-content: start; }
  .pv-logo { width: 11px; height: 11px; border-radius: 3px; }
  .pv-main { flex: 1; border-radius: 4px; padding: 6px; display: grid; gap: 5px; align-content: start; position: relative; }
  .pv-main i { height: 4px; border-radius: 2px; }
  .pv-main b { position: absolute; right: 6px; bottom: 6px; width: 18px; height: 8px; border-radius: 3px; }
  .sys { position: relative; padding: 0; gap: 0; }
  .sys span { flex: 1; height: 100%; }
  .sys :global(svg) { position: absolute; left: calc(50% - 9px); top: calc(50% - 9px); color: #8a8d93; }
  .tn { font-weight: 600; font-size: 13px; padding: 0 4px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .td { font-size: 12.5px; color: var(--text3); padding: 0 4px; display: flex; gap: 4px; align-items: center; white-space: nowrap; }
  .td.warn { color: var(--warn); }
  .warns { margin: 0; padding: 10px 12px; list-style: none; display: grid; gap: 6px; border-radius: var(--r2); background: var(--raise); border: 1px solid var(--line); }
  .warns li { display: flex; gap: 8px; align-items: flex-start; font-size: 12.5px; color: var(--warn); }
  .warns :global(svg) { flex: none; margin-top: 2px; }
  details > :not(summary) { margin-top: 10px; }
  summary { list-style: none; cursor: pointer; display: inline-flex; gap: 4px; align-items: center; font-size: 13px; color: var(--text2); padding: 4px 0; border-radius: var(--r1); }
  summary::-webkit-details-marker { display: none; }
  summary:hover { color: var(--text); }
  summary:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  summary :global(svg) { transition: rotate 0.15s; }
  details[open] summary :global(svg) { rotate: 90deg; }
  .note { margin: 0; color: var(--text2); font-size: 13px; line-height: 1.5; }
  code { font: 12.5px ui-monospace, 'Cascadia Mono', Consolas, monospace; color: var(--text); }
  .code { position: relative; }
  pre { margin: 0; padding: 12px 14px; border-radius: var(--r2); background: var(--raise); border: 1px solid var(--line); font: 12.5px/1.55 ui-monospace, 'Cascadia Mono', Consolas, monospace; color: var(--text2); overflow: auto; }
  .code .btn { position: absolute; top: 8px; right: 8px; }
  kbd { font-size: 12px; }
  @media (max-width: 720px) {
    .dlg { grid-template-columns: 1fr; grid-template-rows: auto minmax(0, 1fr); }
    .side { flex-direction: row; overflow-x: auto; border-right: 0; border-bottom: 1px solid var(--line); padding: 10px; align-items: center; }
    h2, .saved { display: none; }
    .nav { flex: none; }
    .x { top: 8px; }
    .body { padding: 16px; }
    .themes { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .row { flex-wrap: wrap; }
    .seg { width: 100%; }
  }
  @media (prefers-reduced-motion: reduce) { .body { scroll-behavior: auto; } .switch, .switch i, .seg button { transition: none; } }
</style>
