<script lang="ts">
  // What a share visitor sees instead of the files: the link is gone, expired, or needs its password.
  import { HardDrive, Lock, LinkIcon, Clock, CircleAlert, Eye, EyeOff, WifiOff } from '@lucide/svelte';
  import { visit, unlockShare } from '../lib/share.svelte';
  import { identityChanged } from '../lib/state.svelte';

  let password = $state('');
  let show = $state(false);
  let busy = $state(false);
  let error = $state('');
  let input = $state<HTMLInputElement>();

  const code = $derived(visit.error?.code ?? '');
  $effect(() => {
    if (visit.info?.locked) queueMicrotask(() => input?.focus());
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    if (!password) return void (error = 'Type the password.');
    busy = true;
    error = '';
    try {
      await unlockShare(password);
      await identityChanged();
    } catch (err) {
      error = (err as Error).message;
      password = '';
      input?.focus();
    } finally {
      busy = false;
    }
  }
</script>

<div class="gate">
  <div class="card box">
    <span class="logo"><HardDrive size={16} strokeWidth={2.25} /></span>
    {#if visit.info?.locked}
      <h1><Lock size={18} strokeWidth={2} />{visit.info.name} is protected</h1>
      <p>Shared by <b>{visit.info.owner}</b>. Type the password they gave you.</p>
      <form onsubmit={submit} novalidate>
        <div class="pw">
          <input bind:this={input} type={show ? 'text' : 'password'} bind:value={password} aria-label="Password" placeholder="Password"
            autocomplete="current-password" aria-invalid={!!error} aria-describedby="g-err" disabled={busy} oninput={() => (error = '')} />
          <button type="button" class="btn sm" onclick={() => (show = !show)} aria-label={show ? 'Hide password' : 'Show password'}>
            {#if show}<EyeOff size={16} />{:else}<Eye size={16} />{/if}
          </button>
        </div>
        <div class="err" id="g-err" role="alert">{#if error}<span><CircleAlert size={14} strokeWidth={2} />{error}</span>{/if}</div>
        <button type="submit" class="btn primary" disabled={busy}>{busy ? 'Checking…' : 'Open'}</button>
      </form>
    {:else if code === 'share_expired'}
      <h1><Clock size={18} strokeWidth={2} />This link has expired</h1>
      <p>Ask whoever shared it for a new one.</p>
    {:else if code === 'offline'}
      <h1><WifiOff size={18} strokeWidth={2} />Can’t reach the server</h1>
      <p>Check your connection, then reload the page.</p>
      <button class="btn" onclick={() => location.reload()}>Reload</button>
    {:else}
      <h1><LinkIcon size={18} strokeWidth={2} />This link doesn’t work</h1>
      <p>It may have been removed, or the address got cut off. Ask whoever shared it to send it again.</p>
    {/if}
  </div>
</div>

<style>
  .gate { position: fixed; inset: 0; display: grid; place-items: center; background: var(--bg); padding: 24px; }
  .box { width: min(400px, 100%); padding: 28px 24px; display: grid; gap: 12px; }
  .logo { width: 32px; height: 32px; border-radius: 8px; display: grid; place-items: center; background: #0b0b0c; border: 1px solid #2c2a28; }
  .logo :global(svg) { stroke: url(#rcp-sun); }
  h1 { margin: 6px 0 0; font-size: 17px; font-weight: 600; display: flex; gap: 8px; align-items: center; }
  h1 :global(svg) { color: var(--accent); flex: none; }
  p { margin: 0; color: var(--text2); font-size: 13.5px; line-height: 1.5; }
  form { display: grid; gap: 8px; margin-top: 4px; }
  .pw { display: flex; gap: 6px; }
  input { flex: 1; height: 38px; border-radius: var(--r2); border: 1px solid var(--line2); background: var(--surface); color: var(--text); padding: 0 10px; font-size: 14px; }
  input:focus { outline: none; border-color: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); }
  input[aria-invalid='true'] { border-color: var(--danger); }
  .err { min-height: 18px; font-size: 12.5px; color: var(--danger); }
  .err span { display: flex; gap: 6px; align-items: flex-start; }
  .err :global(svg) { flex: none; margin-top: 2px; }
  .box > .btn { justify-self: start; }
  form .btn.primary { height: 36px; justify-content: center; }
</style>
