<script lang="ts">
  // Make a share link (mode 'new'), then show it to copy; or list the user's links (mode 'list').
  import { Share2, Link2, Copy, Check, Lock, Eye, EyeOff, Trash2, Folder, File, CircleAlert } from '@lucide/svelte';
  import { shareDlg, createShare, myShares, removeShare, untilText, openShares, type ShareOut } from '../lib/share.svelte';
  import { copyText } from '../lib/clipboard';
  import { toast } from '../lib/layers.svelte';
  import { pop, fade } from '../lib/motion';

  let { onClose }: { onClose: () => void } = $props();

  const EXPIRY = [
    { label: '1 hour', hours: 1 },
    { label: '1 day', hours: 24 },
    { label: '7 days', hours: 168 },
    { label: '30 days', hours: 720 },
    { label: 'Never', hours: null },
  ];
  let hours = $state<number | null>(24);
  let password = $state('');
  let showPw = $state(false);
  let busy = $state(false);
  let error = $state('');
  let made = $state<ShareOut | null>(null);
  let copied = $state(false);
  let list = $state<ShareOut[] | null>(null);
  let confirm = $state('');
  let box = $state<HTMLDivElement>();

  const abs = (url: string) => location.origin + url;

  $effect(() => {
    if (!shareDlg.open) return;
    error = '';
    busy = false;
    copied = false;
    confirm = '';
    if (shareDlg.mode === 'new') {
      made = null;
      password = '';
      showPw = false;
      hours = 24;
    } else void load();
    queueMicrotask(() => (box?.querySelector('[data-first]') as HTMLElement | null)?.focus());
  });

  async function load() {
    list = null;
    try {
      list = await myShares(shareDlg.mode === 'all');
    } catch (e) {
      error = (e as Error).message;
      list = [];
    }
  }

  function close() {
    shareDlg.open = false;
    onClose();
  }

  async function copy(url: string) {
    const ok = await copyText(abs(url));
    if (ok) {
      copied = true;
      setTimeout(() => (copied = false), 1600);
    } else toast('Couldn’t copy. Your browser blocked the clipboard.', { icon: Link2, kind: 'warn' });
    return ok;
  }

  async function make(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    if (password && password.trim().length < 4) return void (error = 'Use a password of at least 4 characters, or none.');
    busy = true;
    error = '';
    try {
      made = await createShare(shareDlg.path, hours, password.trim());
      await copy(made.url);
      queueMicrotask(() => (box?.querySelector('[data-done]') as HTMLElement | null)?.focus());
    } catch (err) {
      error = (err as Error).message;
    } finally {
      busy = false;
    }
  }

  async function remove(s: ShareOut) {
    if (confirm !== s.id) return void (confirm = s.id);
    try {
      await removeShare(s.id);
      list = list?.filter((x) => x.id !== s.id) ?? null;
      toast(`Link to ${s.name} removed. It no longer opens.`, { icon: Trash2, kind: 'ok' });
    } catch (e) {
      error = (e as Error).message;
    }
    confirm = '';
  }

  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape') { e.preventDefault(); close(); }
    if (e.key === 'Tab' && box) {
      const f = [...box.querySelectorAll<HTMLElement>('button:not(:disabled), input:not(:disabled)')];
      const i = f.indexOf(document.activeElement as HTMLElement);
      if (e.shiftKey && i <= 0) { e.preventDefault(); f.at(-1)?.focus(); }
      else if (!e.shiftKey && i === f.length - 1) { e.preventDefault(); f[0]?.focus(); }
    }
  }
</script>

{#if shareDlg.open}
  <div class="scrim" onclick={close} role="presentation" in:fade out:fade={{ out: true }}></div>
  <div class="dlg card" bind:this={box} role="dialog" aria-modal="true" aria-labelledby="sh-h" tabindex="-1" onkeydown={key} in:pop={{ y: 8 }} out:pop={{ out: true, y: 8 }}>
    {#if shareDlg.mode === 'new' && !made}
      <form onsubmit={make} novalidate>
        <h2 id="sh-h"><Share2 size={18} strokeWidth={1.75} /><span class="trunc">Share {shareDlg.name}</span></h2>
        <p class="note">Anyone with the link can {shareDlg.dir ? 'open this folder and download from it' : 'view and download this file'}. They can’t change anything.</p>
        <div class="lbl" id="sh-exp">Link works for</div>
        <div class="seg" role="radiogroup" aria-labelledby="sh-exp">
          {#each EXPIRY as x, i}
            <button type="button" role="radio" aria-checked={hours === x.hours} data-first={i === 1 ? '' : undefined} onclick={() => (hours = x.hours)}>{x.label}</button>
          {/each}
        </div>
        <label class="lbl" for="sh-pw">Password <span class="opt">(optional)</span></label>
        <div class="pw">
          <input id="sh-pw" type={showPw ? 'text' : 'password'} bind:value={password} placeholder="No password" autocomplete="new-password"
            aria-invalid={!!error} aria-describedby="sh-err" oninput={() => (error = '')} />
          <button type="button" class="btn sm" onclick={() => (showPw = !showPw)} aria-label={showPw ? 'Hide password' : 'Show password'} data-tip={showPw ? 'Hide password' : 'Show password'}>
            {#if showPw}<EyeOff size={16} />{:else}<Eye size={16} />{/if}
          </button>
        </div>
        <div class="err" id="sh-err" role="alert">{#if error}<span><CircleAlert size={14} strokeWidth={2} />{error}</span>{/if}</div>
        <div class="row">
          <button type="button" class="btn ghost" onclick={() => openShares()}>Your links</button>
          <span class="grow"></span>
          <button type="button" class="btn" onclick={close}>Cancel</button>
          <button type="submit" class="btn primary" disabled={busy}>{busy ? 'Making…' : 'Create link'}</button>
        </div>
      </form>
    {:else if shareDlg.mode === 'new' && made}
      <h2 id="sh-h"><Check size={18} strokeWidth={2} /><span class="trunc">Link to {made.name} {copied ? 'copied' : 'ready'}</span></h2>
      <div class="link">
        <input readonly value={abs(made.url)} aria-label="Share link" onfocus={(e) => e.currentTarget.select()} />
        <button class="btn" onclick={() => made && copy(made.url)}>{#if copied}<Check size={16} />Copied{:else}<Copy size={16} />Copy{/if}</button>
      </div>
      <p class="meta">{untilText(made.expires)}{#if made.password} · <Lock size={13} /> Needs the password{/if}</p>
      {#if made.password}<p class="note">Send the password separately, not next to the link.</p>{/if}
      <div class="row">
        <button type="button" class="btn ghost" onclick={() => openShares()}>Your links</button>
        <span class="grow"></span>
        <button class="btn primary" data-done onclick={close}>Done</button>
      </div>
    {:else}
      {@const all = shareDlg.mode === 'all'}
      <h2 id="sh-h"><Link2 size={18} strokeWidth={1.75} />{all ? 'All shared links' : 'Your shared links'}</h2>
      {#if all}<p class="note">Links anyone made on the volumes you manage. Removing one stops it working at once.</p>{/if}
      {#if error}<div class="err" role="alert"><span><CircleAlert size={14} strokeWidth={2} />{error}</span></div>{/if}
      {#if !list}
        <p class="note">Loading…</p>
      {:else if !list.length}
        <p class="note">{#if all}No links on your volumes.{:else}No links yet. Right-click a file or folder and pick <b>Share…</b>, or press <kbd>S</kbd>.{/if}</p>
      {:else}
        <ul class="list">
          {#each list as s (s.id)}
            <li class:dead={s.expired}>
              <span class="ic">{#if s.dir}<Folder size={16} />{:else}<File size={16} />{/if}</span>
              <span class="what">
                <span class="trunc name">{s.name}</span>
                <span class="sub">{untilText(s.expires)}{#if s.password} · <Lock size={12} /> password{/if} · /{s.path}{#if all} · by <b>{s.owner}</b>{/if}</span>
              </span>
              {#if !s.expired}<button class="btn sm" onclick={() => copy(s.url)} data-tip="Copy link" aria-label="Copy link to {s.name}"><Copy size={15} /></button>{/if}
              <button class="btn sm" class:danger={confirm === s.id} onclick={() => remove(s)}
                data-tip={confirm === s.id ? 'Click again to remove' : 'Remove link'} aria-label={confirm === s.id ? `Confirm removing the link to ${s.name}` : `Remove link to ${s.name}`}>
                {#if confirm === s.id}<span class="sure">Remove?</span>{:else}<Trash2 size={15} />{/if}
              </button>
            </li>
          {/each}
        </ul>
      {/if}
      <div class="row"><button class="btn primary" data-first onclick={close}>Close</button></div>
    {/if}
  </div>
{/if}

<style>
  .dlg { position: fixed; left: 50%; top: 16vh; translate: -50% 0; width: min(460px, calc(100vw - 32px)); z-index: 85; padding: 18px; outline: none; display: grid; gap: 10px; }
  form { display: grid; gap: 10px; }
  h2 { margin: 0; font-size: 15px; font-weight: 600; display: flex; gap: 8px; align-items: center; min-width: 0; }
  h2 :global(svg) { color: var(--accent); flex: none; }
  .note { margin: 0; color: var(--text2); font-size: 13px; line-height: 1.45; }
  .meta { margin: 0; color: var(--text2); font-size: 12.5px; display: flex; align-items: center; gap: 4px; }
  .lbl { font-size: 12.5px; color: var(--text3); font-weight: 600; margin-top: 4px; }
  .opt { font-weight: 400; }
  .seg { display: grid; grid-template-columns: repeat(5, 1fr); gap: 2px; padding: 2px; background: var(--surface); border: 1px solid var(--line2); border-radius: var(--r2); }
  .seg button { height: 30px; border-radius: calc(var(--r2) - 2px); font-size: 13px; color: var(--text2); }
  .seg button:hover { color: var(--text); background: var(--hover); }
  .seg button[aria-checked='true'] { background: var(--accent); color: var(--on-accent); font-weight: 600; }
  .seg button:focus-visible { outline: 2px solid var(--text); outline-offset: 1px; }
  .pw, .link { display: flex; gap: 6px; align-items: center; }
  input { flex: 1; min-width: 0; height: 36px; border-radius: var(--r2); border: 1px solid var(--line2); background: var(--surface); color: var(--text); padding: 0 10px; font-size: 14px; }
  input:focus { outline: none; border-color: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); }
  input[aria-invalid='true'] { border-color: var(--danger); }
  .link input { font-size: 13px; }
  .err { min-height: 18px; font-size: 12.5px; color: var(--danger); }
  .err span { display: flex; gap: 6px; align-items: flex-start; }
  .err :global(svg) { flex: none; margin-top: 2px; }
  .row { display: flex; justify-content: flex-end; gap: 8px; align-items: center; margin-top: 4px; }
  .grow { flex: 1; }
  .ghost { color: var(--text2); }
  .trunc { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .list { list-style: none; margin: 0; padding: 0; display: grid; gap: 2px; max-height: 50vh; overflow: auto; }
  .list li { display: flex; align-items: center; gap: 10px; padding: 6px 4px 6px 8px; border-radius: var(--r2); }
  .list li:hover { background: var(--hover); }
  .list .ic { color: var(--text3); display: grid; }
  .what { flex: 1; min-width: 0; display: grid; }
  .name { font-size: 13.5px; }
  .sub { font-size: 12.5px; color: var(--text3); display: flex; align-items: center; gap: 4px; white-space: nowrap; overflow: hidden; }
  .dead .name { color: var(--text3); text-decoration: line-through; }
  .sure { font-size: 12.5px; padding: 0 6px; font-weight: 600; }
  kbd { font-size: 12.5px; }
</style>
