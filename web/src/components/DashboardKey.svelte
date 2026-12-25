<script lang="ts">
  // Settings, Links & drive: the key a dashboard (Yavka, Homepage) reads its numbers with.
  import { Gauge, Copy, Check, TriangleAlert } from '@lucide/svelte';
  import { tick } from 'svelte';
  import { dashKey, makeDashKey, dropDashKey, type DashKey } from '../lib/server.svelte';
  import { copyText } from '../lib/clipboard';
  import { ago } from '../lib/format';

  let have = $state.raw<DashKey | null>(null);
  let error = $state('');
  let busy = $state(false);
  let asking = $state(false);
  let copied = $state(false);
  let box = $state<HTMLDivElement>();

  async function run(f: () => Promise<DashKey>, then?: string) {
    busy = true;
    error = '';
    try {
      have = await f();
      asking = false;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
    }
    if (!then) return;
    // The button that was pressed is gone: keep the keyboard where the action is.
    await tick();
    box?.querySelector<HTMLElement>(then)?.focus();
  }
  void run(dashKey);
  const remove = () => run(async () => (await dropDashKey(), { created: null }), '.make');
  async function ask() {
    asking = true;
    await tick();
    box?.querySelector<HTMLElement>('.no')?.focus();
  }
  async function copy() {
    if (!have?.key || !(await copyText(have.key))) return;
    copied = true;
    setTimeout(() => (copied = false), 1600);
  }
</script>

<div class="dk" bind:this={box}>
  <div class="top">
    <span class="txt">
      <span class="lbl"><Gauge size={15} />Dashboard key</span>
      <span class="hint">
        {#if error}<span class="err" role="alert"><TriangleAlert size={13} />{error}</span>
        {:else if asking}Your dashboard stops showing numbers until it gets a new key.
        {:else if have?.created && !have.key}Made {ago(have.created).toLowerCase()}. It shows free space and file counts, and opens no files.
        {:else}Free space and file counts for Yavka or another dashboard. It opens no files.{/if}
      </span>
    </span>
    {#if asking}
      <span class="acts"><button class="btn no" onclick={() => (asking = false)}>Keep it</button><button class="btn danger" disabled={busy} onclick={remove}>Remove key</button></span>
    {:else if have?.created}<button class="btn rm" disabled={busy} onclick={ask}>Remove…</button>
    {:else if have}<button class="btn make" disabled={busy} onclick={() => run(makeDashKey, '.copy')}>Make a key</button>
    {:else if error}<button class="btn" onclick={() => run(dashKey)}>Try again</button>{/if}
  </div>
  {#if have?.key && !asking}
    <div class="key">
      <input readonly value={have.key} aria-label="Dashboard key" onfocus={(e) => e.currentTarget.select()} />
      <button class="btn primary copy" onclick={copy}>{#if copied}<Check size={15} />Copied{:else}<Copy size={15} />Copy{/if}</button>
    </div>
    <p class="hint">Copy it now: it can’t be shown again. In Yavka, put it in the card’s <code>key</code> with <code>type: rs-copyparty</code>.</p>
  {/if}
</div>

<style>
  .dk { padding: 10px 14px; border-top: 1px solid var(--line); display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; }
  .dk:first-child { border-top: 0; }
  .top { display: flex; align-items: center; justify-content: space-between; gap: 16px; min-height: 38px; }
  .txt { display: grid; gap: 2px; min-width: 0; }
  .lbl { font-size: 13.5px; font-weight: 500; display: inline-flex; align-items: center; gap: 8px; }
  .lbl :global(svg) { color: var(--text3); }
  .hint { margin: 0; font-size: 12.5px; color: var(--text3); }
  .err { color: var(--danger); display: inline-flex; gap: 6px; align-items: center; }
  .btn { flex: none; border: 1px solid var(--line2); padding: 0 12px; }
  .btn.primary { border-color: transparent; }
  .acts { display: flex; gap: 8px; flex: none; }
  .key { display: flex; gap: 8px; }
  input { flex: 1; min-width: 0; height: 36px; border-radius: var(--r2); border: 1px solid var(--line2); background: var(--raise); padding: 0 10px; font: 13px ui-monospace, 'Cascadia Mono', Consolas, monospace; }
  input:focus { border-color: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); }
  code { font: 12.5px ui-monospace, 'Cascadia Mono', Consolas, monospace; color: var(--text2); }
  @media (max-width: 560px) { .top { flex-wrap: wrap; gap: 8px; } }
</style>
