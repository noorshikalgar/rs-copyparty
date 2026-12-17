<script lang="ts">
  // Settings: theme (built-in + the server's user themes), how files show, and where your links live.
  // Every choice applies at once and is remembered in this browser; there is no Save button.
  import { Settings as Gear, X, Check, Copy, TriangleAlert, Monitor, Link2, HardDrive, ShieldCheck, ChevronRight } from '@lucide/svelte';
  import { settings, driveHelp } from '../lib/layers.svelte';
  import { app } from '../lib/state.svelte';
  import { shareId } from '../lib/api';
  import { openShares } from '../lib/share.svelte';
  import { themes, BUILTIN, userId, TEMPLATE, type UserTheme } from '../lib/themes.svelte';
  import { copyText } from '../lib/clipboard';
  import { pop, fade } from '../lib/motion';

  let { onClose }: { onClose: () => void } = $props();
  let box = $state<HTMLDivElement>();
  let copied = $state(false);

  // Preview colours of the built-ins (from app.css): background, surface, text, dim text, accent, logo.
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
    ...BUILTIN.map((b) => ({ pref: b.id as string, name: b.name, pv: PV[b.id], warnings: [] as string[] })),
    ...themes.user.map((t) => ({ pref: userId(t.id), name: t.name, pv: userPv(t), warnings: t.warnings })),
  ]);
  const admin = $derived(!!app.info?.volumes.some((v) => v.perms.admin));

  $effect(() => {
    if (settings.open) queueMicrotask(() => box?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus());
  });
  function close() {
    settings.open = false;
    onClose();
  }
  function set<K extends 'theme' | 'view' | 'layout' | 'rail' | 'details'>(k: K, v: (typeof app)[K]) {
    app[k] = v;
    app.savePrefs();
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

{#snippet seg<T extends string>(label: string, k: 'view' | 'layout' | 'rail', opts: [T, string][])}
  <div class="field">
    <span class="lbl" id="lbl-{k}">{label}</span>
    <div class="seg" role="radiogroup" aria-labelledby="lbl-{k}" tabindex="-1" onkeydown={radios}>
      {#each opts as [v, name] (v)}
        <button role="radio" aria-checked={app[k] === v} tabindex={app[k] === v ? 0 : -1} onclick={() => set(k, v as never)}>{name}</button>
      {/each}
    </div>
  </div>
{/snippet}

{#if settings.open}
  <div class="scrim" onclick={close} role="presentation" in:fade out:fade={{ out: true }}></div>
  <div class="dlg card" bind:this={box} role="dialog" aria-modal="true" aria-labelledby="st-h" tabindex="-1" onkeydown={key} in:pop={{ y: 8 }} out:pop={{ out: true, y: 8 }}>
    <header>
      <h2 id="st-h"><Gear size={18} strokeWidth={1.75} />Settings</h2>
      <button class="btn sm" onclick={close} data-tip="Close" data-kbd="Esc" aria-label="Close"><X size={16} /></button>
    </header>

    <div class="body">
      <section aria-labelledby="st-theme">
        <h3 id="st-theme">Theme</h3>
        <div class="themes" role="radiogroup" aria-labelledby="st-theme" tabindex="-1" onkeydown={radios}>
          <button role="radio" class="th" aria-checked={app.theme === 'system'} tabindex={app.theme === 'system' ? 0 : -1} onclick={() => set('theme', 'system')}>
            <span class="pv sys" aria-hidden="true"><span style:background={PV.light[1]}></span><span style:background={PV.dark[1]}></span><Monitor size={18} /></span>
            <span class="tn">System{#if app.theme === 'system'}<Check size={14} />{/if}</span>
            <span class="td">Light or dark, like your device</span>
          </button>
          {#each cards as c (c.pref)}
            {@const [bg, surface, text, text3, accent, la, lc] = c.pv}
            <button role="radio" class="th" aria-checked={app.theme === c.pref} tabindex={app.theme === c.pref ? 0 : -1} onclick={() => set('theme', c.pref)}>
              <span class="pv" style:background={bg} aria-hidden="true">
                <span class="pv-rail"><i class="pv-logo" style:background="linear-gradient(45deg, {la}, {lc})"></i></span>
                <span class="pv-main" style:background={surface}>
                  <i style:background={text} style:width="62%"></i>
                  <i style:background={text3} style:width="44%"></i>
                  <i style:background={text3} style:width="52%"></i>
                  <b style:background={accent}></b>
                </span>
              </span>
              <span class="tn">{c.name}{#if app.theme === c.pref}<Check size={14} />{/if}</span>
              {#if c.warnings.length}
                <span class="tw"><TriangleAlert size={13} />{c.warnings.length} {c.warnings.length === 1 ? 'issue' : 'issues'}</span>
              {:else}
                <span class="td">{c.pref.startsWith('user:') ? 'From the themes folder' : 'Built in'}</span>
              {/if}
            </button>
          {/each}
        </div>
        {#each cards.filter((c) => c.warnings.length && app.theme === c.pref) as c (c.pref)}
          <ul class="warns" aria-label="Issues in {c.name}">
            {#each c.warnings as w (w)}<li><TriangleAlert size={13} />{w}</li>{/each}
          </ul>
        {/each}
        <details>
          <summary><ChevronRight size={14} />Make your own theme</summary>
          <p class="note">Save a small <code>.toml</code> file in the <code>themes</code> folder beside the server's config
            (Docker: <code>/config/themes</code>), then reload this page. Only colours you set change; text that would be hard
            to read is replaced, and the reason shows here.</p>
          <div class="code">
            <pre>{TEMPLATE}</pre>
            <button class="btn sm" onclick={copy} aria-label="Copy the example theme">{#if copied}<Check size={15} />Copied{:else}<Copy size={15} />Copy{/if}</button>
          </div>
          <p class="note small">Colour names: bg, surface, raise, hover, sel, line, line2, text, text2, text3, accent, on-accent, ok, warn, danger, folder-fill, folder-line, logo-tile, logo-edge.</p>
        </details>
      </section>

      <section aria-labelledby="st-view">
        <h3 id="st-view">View</h3>
        {@render seg('Files as', 'view', [['list', 'List'], ['grid', 'Grid']])}
        {@render seg('Layout', 'layout', [['flat', 'Flat'], ['islands', 'Islands']])}
        {#if !shareId}{@render seg('Sidebar', 'rail', [['full', 'Full'], ['mini', 'Icons only']])}{/if}
        <div class="field">
          <span class="lbl" id="lbl-det">Details panel</span>
          <div class="seg" role="radiogroup" aria-labelledby="lbl-det" tabindex="-1" onkeydown={radios}>
            <button role="radio" aria-checked={app.details} tabindex={app.details ? 0 : -1} onclick={() => set('details', true)}>Shown</button>
            <button role="radio" aria-checked={!app.details} tabindex={app.details ? -1 : 0} onclick={() => set('details', false)}>Hidden</button>
          </div>
        </div>
      </section>

      {#if !shareId && (app.user || app.info?.features.includes('dav'))}
        <section aria-labelledby="st-links">
          <h3 id="st-links">Links and drive</h3>
          <div class="links">
            {#if app.user}<button class="go" onclick={() => then(() => openShares())}><Link2 size={16} />Your shared links<ChevronRight size={14} /></button>{/if}
            {#if admin}<button class="go" onclick={() => then(() => openShares(true))}><ShieldCheck size={16} />All shared links on your volumes<ChevronRight size={14} /></button>{/if}
            {#if app.info?.features.includes('dav')}<button class="go" onclick={() => then(() => (driveHelp.open = true))}><HardDrive size={16} />Connect as a drive<ChevronRight size={14} /></button>{/if}
          </div>
        </section>
      {/if}

      <p class="about">rs-copyparty {app.info?.version ?? ''} · inspired by <a href="https://github.com/9001/copyparty" target="_blank" rel="noreferrer">copyparty</a> · saved in this browser</p>
    </div>
  </div>
{/if}

<style>
  .dlg { position: fixed; left: 50%; top: 8vh; translate: -50% 0; width: min(620px, calc(100vw - 32px)); max-height: 84vh; z-index: 85; outline: none; display: flex; flex-direction: column; }
  header { display: flex; align-items: center; justify-content: space-between; padding: 14px 14px 10px 18px; border-bottom: 1px solid var(--line); }
  h2 { margin: 0; font-size: 15px; font-weight: 600; display: flex; gap: 8px; align-items: center; }
  h2 :global(svg) { color: var(--accent); }
  .body { overflow: auto; padding: 8px 18px 16px; display: grid; gap: 18px; }
  section { display: grid; gap: 10px; }
  h3 { margin: 8px 0 0; font-size: 12.5px; font-weight: 600; color: var(--text3); text-transform: uppercase; letter-spacing: 0.04em; }
  .themes { display: grid; grid-template-columns: repeat(auto-fill, minmax(132px, 1fr)); gap: 8px; }
  .th { display: grid; gap: 4px; padding: 6px 6px 8px; border-radius: var(--r3); border: 1px solid var(--line2); text-align: left; }
  .th:hover { border-color: var(--text3); }
  .th[aria-checked='true'] { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); }
  .th:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .pv { height: 64px; border-radius: var(--r2); display: flex; gap: 4px; padding: 5px; overflow: hidden; border: 1px solid rgba(128, 128, 128, 0.25); }
  .pv-rail { width: 18px; display: grid; align-content: start; }
  .pv-logo { width: 12px; height: 12px; border-radius: 3px; }
  .pv-main { flex: 1; border-radius: 4px; padding: 6px; display: grid; gap: 5px; align-content: start; position: relative; }
  .pv-main i { height: 4px; border-radius: 2px; }
  .pv-main b { position: absolute; right: 6px; bottom: 6px; width: 18px; height: 8px; border-radius: 3px; }
  .sys { position: relative; padding: 0; gap: 0; color: #7f8288; place-items: center; }
  .sys span { flex: 1; height: 100%; }
  .sys :global(svg) { position: absolute; left: calc(50% - 9px); top: calc(50% - 9px); color: #8a8d93; }
  .tn { font-weight: 600; font-size: 13px; display: flex; align-items: center; gap: 4px; padding: 0 2px; }
  .tn :global(svg) { color: var(--accent); }
  .td, .tw { font-size: 12.5px; color: var(--text3); padding: 0 2px; display: flex; gap: 4px; align-items: center; }
  .tw { color: var(--warn); }
  .warns { margin: 0; padding: 8px 10px; list-style: none; display: grid; gap: 4px; border-radius: var(--r2); background: var(--raise); }
  .warns li { display: flex; gap: 6px; align-items: flex-start; font-size: 12.5px; color: var(--warn); }
  .warns :global(svg) { flex: none; margin-top: 2px; }
  details { border-radius: var(--r2); }
  summary { list-style: none; cursor: pointer; display: inline-flex; gap: 4px; align-items: center; font-size: 13px; color: var(--text2); padding: 4px 0; border-radius: var(--r1); }
  summary::-webkit-details-marker { display: none; }
  summary:hover { color: var(--text); }
  summary:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  summary :global(svg) { transition: rotate 0.15s; }
  details[open] summary :global(svg) { rotate: 90deg; }
  details > :not(summary) { margin-top: 8px; }
  .note { margin: 0; color: var(--text2); font-size: 13px; line-height: 1.5; }
  .small { font-size: 12.5px; color: var(--text3); }
  code { font: 12.5px ui-monospace, 'Cascadia Mono', Consolas, monospace; color: var(--text); }
  .code { position: relative; }
  pre { margin: 0; padding: 10px 12px; border-radius: var(--r2); background: var(--raise); border: 1px solid var(--line); font: 12.5px/1.55 ui-monospace, 'Cascadia Mono', Consolas, monospace; color: var(--text2); overflow: auto; }
  .code .btn { position: absolute; top: 6px; right: 6px; }
  .field { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .lbl { font-size: 13.5px; }
  .seg { display: flex; gap: 2px; padding: 2px; background: var(--surface); border: 1px solid var(--line2); border-radius: var(--r2); }
  .seg button { height: 28px; padding: 0 12px; border-radius: calc(var(--r2) - 2px); font-size: 13px; color: var(--text2); }
  .seg button:hover { color: var(--text); background: var(--hover); }
  .seg button[aria-checked='true'] { background: var(--accent); color: var(--on-accent); font-weight: 600; }
  .seg button:focus-visible { outline: 2px solid var(--text); outline-offset: 1px; }
  .links { display: grid; gap: 2px; }
  .go { display: flex; align-items: center; gap: 10px; height: 36px; padding: 0 8px; border-radius: var(--r2); font-size: 13.5px; text-align: left; }
  .go :global(svg:first-child) { color: var(--text3); }
  .go :global(svg:last-child) { margin-left: auto; color: var(--text3); }
  .go:hover { background: var(--hover); }
  .go:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  .about { margin: 4px 0 0; font-size: 12.5px; color: var(--text3); }
  .about a { color: var(--text2); }
  @media (max-width: 520px) { .field { flex-direction: column; align-items: stretch; } .seg button { flex: 1; } }
</style>
